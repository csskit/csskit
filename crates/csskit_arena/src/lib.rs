#![doc = include_str!("../README.md")]

use std::alloc::{AllocError, Allocator, Layout};
use std::cell::Cell;
use std::ptr::NonNull;

#[cfg(feature = "collections")]
mod arena_box;
#[cfg(feature = "collections")]
mod arena_string;
#[cfg(feature = "collections")]
mod arena_vec;
mod pool;
#[cfg(feature = "collections")]
mod raw_vec;
mod vm;

#[cfg(feature = "collections")]
pub use arena_box::Box;
#[cfg(feature = "collections")]
pub use arena_string::String;
#[cfg(feature = "collections")]
pub use arena_vec::{Drain, ExtractIf, IntoIter, Splice, TryReserveError, Vec};

/// Required alignment of the arena region (4 GiB), so that `ptr as u32` equals the byte offset
/// within the region. Where nothing is reserved or 32-bit targets that already express 4gb, this is `1`.
#[cfg(all(target_pointer_width = "64", any(unix, windows)))]
pub const BLOCK_ALIGN: usize = 4 * 1024 * 1024 * 1024;
#[cfg(not(all(target_pointer_width = "64", any(unix, windows))))]
pub const BLOCK_ALIGN: usize = 1;

/// Maximum usable size of the arena region (just under 2 GiB), so that no allocation crosses a
/// 4 GiB boundary and every offset fits in a `u32`.
pub const MAX_BLOCK_SIZE: usize = 2 * 1024 * 1024 * 1024 - 16;

/// Smallest step the arena takes when it needs more room: bytes committed the first time a Windows arena is written
/// to, and the size of the first chunk where nothing can be reserved. Growth doubles from there.
const INITIAL_COMMIT: usize = 64 * 1024;

/// Alignment of a chunk from the global allocator: enough for any fundamental type, and raised to the requested
/// alignment when a single allocation needs more.
const CHUNK_ALIGN: usize = 16;

/// How a chunk's memory was obtained, which determines what (if anything) happens on drop.
#[derive(Clone, Copy)]
enum Backing {
	/// Address space reserved by this crate. `reservation` and `reserved` identify the whole reservation.
	Reservation { reservation: NonNull<u8>, reserved: usize },
	/// A block from the global allocator, for targets that cannot reserve address space lazily.
	Heap(Layout),
	/// Memory owned by the caller (e.g. a V8 `ArrayBuffer`). Never freed by the arena.
	Borrowed,
}

#[derive(Clone, Copy)]
struct Region {
	base: NonNull<u8>,
	size: usize,
	backing: Backing,
}

/// A chunk the arena has bumped past, kept in a chain so every chunk is released when the arena is.
struct Chunk {
	region: Region,
	/// High-water mark of bytes handed out from the chunk, which is how much of it is resident.
	used: usize,
	prev: Option<NonNull<Chunk>>,
}

const SMALLEST_VACATED: usize = 64;

/// Where the target allows it the region begins at a 4 GiB-aligned address and is at most [`MAX_BLOCK_SIZE`] bytes, so
/// the low 32 bits of any interior pointer equal its byte offset within the region. Allocation is a pointer bump, or
/// takes storage that an earlier allocation left when it grew elsewhere; deallocation of individual items is a no-op
/// (every chunk is freed at once on drop; or never if using borrowed memory).
pub struct Arena {
	/// Current region: base, size, and backing.
	region: Cell<Region>,
	/// Bump cursor: byte offset of the next free position within the chunk.
	cursor: Cell<usize>,
	/// High-water mark of bytes handed out from this chunk. A reset rewinds the cursor but not the pages behind it, so
	/// this and not the cursor is how much of the chunk is resident.
	resident: Cell<usize>,
	limit: Cell<usize>,
	frontier: Cell<Option<usize>>,
	/// Bytes of the chunk backed by physical memory. Windows has no lazy commit, so the arena commits as it bumps.
	#[cfg(windows)]
	committed: Cell<usize>,
	/// Chunks the arena has bumped past. `None` unless it ran out of room and had to add one.
	prev: Cell<Option<NonNull<Chunk>>>,
	/// Bytes handed out from, and total usable size of, the chunks in `prev`.
	prev_used: Cell<usize>,
	prev_size: Cell<usize>,
}

impl Arena {
	/// Create a self-allocated arena.
	///
	/// Where address space can be reserved lazily the first chunk is the full [`MAX_BLOCK_SIZE`] region, costing no
	/// physical memory until written to, so one non-relocating chunk serves arbitrarily large parses. Elsewhere every
	/// byte of a chunk is paid for up front, so the arena starts small and adds chunks as it fills.
	#[inline]
	pub fn new() -> Self {
		let size = if vm::RESERVABLE { MAX_BLOCK_SIZE } else { INITIAL_COMMIT };
		let region = Self::new_chunk(size).expect("arena backing reservation failed");
		Self::from_region(region)
	}

	/// Create a self-allocated arena from a capacity hint.
	///
	/// On targets with virtual memory the hint is rounded up to a reusable size class. Elsewhere it is used exactly.
	/// The arena may add chunks when the initial region fills.
	///
	/// # Panics
	/// Panics if the backing allocation fails.
	pub fn with_capacity(size: usize) -> Self {
		let requested = size.clamp(1, MAX_BLOCK_SIZE);
		let region = Self::new_chunk(requested).expect("arena backing reservation failed");
		Self::from_region(region)
	}

	/// Take `size` usable bytes for a chunk: reserved address space where the target has it, a block from the global
	/// allocator otherwise.
	fn new_chunk(size: usize) -> Option<Region> {
		let size = size.clamp(1, MAX_BLOCK_SIZE);
		let reservation_size =
			if vm::RESERVABLE { size.max(INITIAL_COMMIT).next_power_of_two().min(MAX_BLOCK_SIZE) } else { size };
		pool::take(reservation_size)
			.or_else(|| vm::reserve(reservation_size))
			.map(|reservation| Region {
				base: reservation.base,
				size: reservation.size,
				backing: Backing::Reservation { reservation: reservation.reservation, reserved: reservation.reserved },
			})
			.or_else(|| Self::heap_chunk(size, CHUNK_ALIGN))
	}

	/// Take `size` bytes from the global allocator for a chunk, aligned to at least `align`.
	///
	/// `None` for a zero-sized or otherwise unrepresentable request: a chunk with no room is no use to the arena, and
	/// the global allocator may not be asked for zero bytes.
	fn heap_chunk(size: usize, align: usize) -> Option<Region> {
		let layout = Layout::from_size_align(size, align).ok().filter(|layout| layout.size() > 0)?;
		// SAFETY: the layout is not zero sized.
		let base = NonNull::new(unsafe { std::alloc::alloc(layout) })?;
		Some(Region { base, size: layout.size(), backing: Backing::Heap(layout) })
	}

	fn from_region(region: Region) -> Self {
		Self {
			region: Cell::new(region),
			cursor: Cell::new(0),
			limit: Cell::new(region.size),
			frontier: Cell::new(None),
			resident: Cell::new(0),
			#[cfg(windows)]
			committed: Cell::new(if matches!(region.backing, Backing::Reservation { .. }) { 0 } else { region.size }),
			prev: Cell::new(None),
			prev_used: Cell::new(0),
			prev_size: Cell::new(0),
		}
	}

	/// Create an arena over caller-owned memory.
	///
	/// Intended for bindings where the original caller owns the memory, e.g. NAPI JS where `ArrayBuffer` is owned and
	/// already allocated.
	///
	/// # Safety
	/// `ptr` must be the base of a live, writable region of at least `size` bytes that outlives the arena, aligned to
	/// [`BLOCK_ALIGN`] and no larger than [`MAX_BLOCK_SIZE`], and it must not be handed to another allocator.
	pub unsafe fn from_raw_parts(ptr: NonNull<u8>, size: usize) -> Self {
		debug_assert!((ptr.as_ptr() as usize).is_multiple_of(BLOCK_ALIGN), "borrowed arena base must be 4 GiB aligned");
		debug_assert!(size <= MAX_BLOCK_SIZE, "borrowed arena must not exceed MAX_BLOCK_SIZE");
		Self::from_region(Region { base: ptr, size, backing: Backing::Borrowed })
	}
	/// The base address of the current usable region.
	#[inline]
	pub fn base_ptr(&self) -> NonNull<u8> {
		self.region.get().base
	}

	/// Whether every allocation lives in one region starting at [`Arena::base_ptr`], and so whether the low 32 bits of
	/// every pointer handed out is its offset into that region.
	///
	/// - Over a reserved region this is [`Arena::base_ptr`], until the arena has to add a chunk: there is then no
	///   single region left to be an offset into, and this becomes `None`.
	/// - Where pointers are 32 bits wide they already are their own offsets, so the base is `0` however many chunks
	///   the arena holds: the buffer is the whole address space, which on wasm32 is the linear memory the binding
	///   layer already has.
	/// - On a 64 bit target with nothing to reserve - wasm64 under `memory64`, whose linear memory may exceed 4 GiB -
	///   a pointer's upper half is unconstrained, so its low 32 bits mean nothing and this is always `None`.
	#[inline]
	pub fn transfer_base(&self) -> Option<usize> {
		if !cfg!(target_pointer_width = "64") {
			return Some(0);
		}
		// `BLOCK_ALIGN` is 1 without a reservation, so the alignment alone would wave anything through; and a
		// reservation that fell back to the global allocator is unaligned even though `RESERVABLE` holds.
		let region = self.region.get();
		let base = region.base.as_ptr() as usize;
		(vm::RESERVABLE && self.prev.get().is_none() && base.is_multiple_of(BLOCK_ALIGN)).then_some(base)
	}

	/// Number of bytes the arena has advanced past. An allocation placed in reused storage does not add to it.
	#[inline]
	pub fn used_bytes(&self) -> usize {
		self.prev_used.get() + self.frontier_offset()
	}
	/// Total usable capacity of every chunk in bytes.
	#[inline]
	pub fn capacity(&self) -> usize {
		self.prev_size.get() + self.region.get().size
	}

	/// Release every allocation at once by rewinding the bump cursor to the start of the first chunk, freeing any chunk
	/// the arena had to add.
	///
	/// Takes `&mut self` so no allocation can outlive the reset. The first chunk's memory is retained.
	pub fn reset(&mut self) {
		self.resident.set(self.resident_bytes());
		self.cursor.set(0);
		self.frontier.set(None);
		while let Some(node) = self.prev.get() {
			// SAFETY: every chunk in the chain came from `Box::into_non_null`, and `&mut self` proves nothing allocated from
			// the chunk being dropped is still live.
			let chunk = *unsafe { std::boxed::Box::from_non_null(node) };
			// SAFETY: as above.
			unsafe { release(self.region.get(), self.resident.get()) };
			self.region.set(chunk.region);
			self.resident.set(chunk.used);
			self.prev.set(chunk.prev);
			// Every chunk the arena added comes from the global allocator, so is backed in full.
			#[cfg(windows)]
			self.committed.set(chunk.region.size);
		}
		self.limit.set(self.region.get().size);
		self.prev_used.set(0);
		self.prev_size.set(0);
	}

	/// How many bytes of the chunk being bumped from have ever been handed out, and so how much of it is resident.
	#[inline]
	fn resident_bytes(&self) -> usize {
		self.resident.get().max(self.frontier_offset())
	}

	#[inline]
	fn frontier_offset(&self) -> usize {
		self.frontier.get().unwrap_or(self.cursor.get())
	}
}

/// Give a chunk's memory back to the thread's pool where it is reserved address space and the pool has room, and to the
/// OS otherwise. `used` is how many bytes of the chunk were handed out.
///
/// # Safety
/// `region` must be exactly what the chunk was built with, and nothing allocated from it may outlive the
/// call.
unsafe fn release(region: Region, used: usize) {
	match region.backing {
		Backing::Reservation { reservation, reserved } => {
			let kept = vm::Reservation { reservation, reserved, base: region.base, size: region.size };
			// SAFETY: the caller guarantees nothing allocated from the chunk is live.
			if unsafe { pool::give(kept, used) } {
				return;
			}
			// SAFETY: `reservation`/`reserved` are exactly what `vm::reserve` returned.
			unsafe { vm::release(reservation, reserved) };
		}
		// SAFETY: `base`/`layout` are exactly what the global allocator was asked for.
		Backing::Heap(layout) => unsafe { std::alloc::dealloc(region.base.as_ptr(), layout) },
		Backing::Borrowed => {}
	}
}

/// Bytes to skip from `addr` to reach the next multiple of `align`.
#[inline]
fn pad_to(addr: usize, align: usize) -> usize {
	debug_assert!(align.is_power_of_two(), "Layout alignment is always a power of two");
	(align - (addr & (align - 1))) & (align - 1)
}

/// How far to commit when `end` bytes are needed and `committed` are already backed, given a region of `size` bytes.
///
/// Growth doubles so that a parse does not pay a syscall per bump, but never overshoots the chunk nor undershoots
/// what was asked for. Only Windows commits, but the arithmetic is compiled everywhere so it can be tested everywhere.
#[inline]
#[cfg(any(test, windows))]
fn commit_target(end: usize, committed: usize, size: usize) -> usize {
	end.max(committed.saturating_mul(2)).max(INITIAL_COMMIT).min(size).max(end)
}

impl Arena {
	/// Ensure the chunk is backed by physical memory up to `end`, which must be within the chunk.
	#[cfg(windows)]
	#[cold]
	#[inline(never)]
	fn commit_to(&self, end: usize) -> bool {
		let region = self.region.get();
		let committed = self.committed.get();
		let target = commit_target(end, committed, region.size);
		// SAFETY: `committed <= target <= size`, so the range lies within the reservation.
		let ptr = unsafe { region.base.add(committed) };
		// SAFETY: ditto.
		if !unsafe { vm::commit(ptr, target - committed) } {
			return false;
		}
		self.committed.set(target);
		true
	}
	/// Retire the current chunk and bump from a fresh, larger one able to serve `layout`.
	#[cold]
	#[inline(never)]
	fn grow_chunk(&self, layout: Layout) -> Option<NonNull<[u8]>> {
		let region = self.region.get();
		if matches!(region.backing, Backing::Borrowed) {
			return None;
		}
		let total = self.capacity();
		// The arena stays within MAX_BLOCK_SIZE however many chunks it takes, so every offset it hands out still fits
		// in a u32.
		let spare = MAX_BLOCK_SIZE.checked_sub(total)?;
		// Double, so growth costs a logarithmic number of allocations, but never less than the request nor more than
		// the budget leaves.
		let size = layout.size().max(total.max(INITIAL_COMMIT).min(spare));
		if size > spare {
			return None;
		}
		// Aligning the chunk to the request means the allocation fits at its base.
		let new_region = Self::heap_chunk(size, layout.align().max(CHUNK_ALIGN))?;
		let retired = Chunk { region, used: self.resident_bytes(), prev: self.prev.get() };
		self.prev_used.set(self.prev_used.get() + self.cursor.get());
		self.prev_size.set(total);
		self.prev.set(Some(std::boxed::Box::into_non_null(std::boxed::Box::new(retired))));
		self.region.set(new_region);
		self.cursor.set(0);
		self.limit.set(new_region.size);
		self.resident.set(0);
		// A chunk from the global allocator is backed in full.
		#[cfg(windows)]
		self.committed.set(new_region.size);
		// The fresh chunk is big enough and aligned for `layout`, so this cannot recurse again.
		self.bump(layout)
	}

	/// Bump-allocate `layout.size()` bytes aligned to `layout.align()`.
	///
	/// Returns `None` if the arena is exhausted.
	#[inline]
	fn bump(&self, layout: Layout) -> Option<NonNull<[u8]>> {
		let align = layout.align();
		let bytes = layout.size();
		debug_assert!(align.is_power_of_two(), "Layout alignment is always a power of two");
		let region = self.region.get();
		let start = self.cursor.get();
		debug_assert!(start <= region.size, "cursor must never exceed the chunk size");
		// Round the cursor up to the requested alignment. It is the address that is rounded rather than the offset: a
		// chunk from the global allocator is only CHUNK_ALIGN aligned, so an aligned offset within it need not be one.
		let aligned = start + pad_to(region.base.as_ptr() as usize + start, align);
		let end = aligned.checked_add(bytes)?;
		if end > self.limit.get() {
			return self.bump_past_limit(layout);
		}
		#[cfg(windows)]
		if end > self.committed.get() && !self.commit_to(end) {
			return None;
		}
		debug_assert!(aligned >= start && end >= aligned, "bump must advance the cursor monotonically");
		self.cursor.set(end);
		// SAFETY: `aligned + bytes <= limit <= size`, so the range is within the chunk.
		let ptr = unsafe { region.base.add(aligned) };
		debug_assert_eq!(ptr.as_ptr() as usize % align, 0, "returned pointer must satisfy the requested alignment");
		Some(NonNull::slice_from_raw_parts(ptr, bytes))
	}

	#[inline(never)]
	fn bump_past_limit(&self, layout: Layout) -> Option<NonNull<[u8]>> {
		let Some(frontier) = self.frontier.take() else {
			return self.grow_chunk(layout);
		};
		let region = self.region.get();
		let start = self.cursor.replace(frontier);
		let end = self.limit.replace(region.size);
		let block = self.bump(layout);
		if end - start >= SMALLEST_VACATED && self.region.get().base == region.base {
			self.fill_vacated(start, end);
		}
		block
	}

	#[inline]
	fn fill_vacated(&self, start: usize, end: usize) {
		self.frontier.set(Some(self.frontier_offset()));
		self.cursor.set(start);
		self.limit.set(end);
	}

	#[inline]
	fn vacated_bytes(&self) -> usize {
		if self.frontier.get().is_some() { self.limit.get() - self.cursor.get() } else { 0 }
	}

	/// A zero-length allocation at the cursor.
	///
	/// Nothing is written, so the cursor does not move and the pages need not be committed, but the pointer is still an
	/// interior pointer of the chunk: handing out an out-of-region dangling pointer would break raw transfer, whose
	/// offsets are the low 32 bits of every pointer.
	#[inline]
	fn empty(&self, align: usize) -> Option<NonNull<[u8]>> {
		let region = self.region.get();
		let start = self.cursor.get();
		let aligned = start + pad_to(region.base.as_ptr() as usize + start, align);
		if aligned > region.size {
			return None;
		}
		// SAFETY: `aligned <= size`, so the address is within the chunk.
		let ptr = unsafe { region.base.add(aligned) };
		Some(NonNull::slice_from_raw_parts(ptr, 0))
	}
}

impl std::fmt::Debug for Arena {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Arena").field("capacity", &self.capacity()).field("used", &self.used_bytes()).finish()
	}
}

impl Default for Arena {
	#[inline]
	fn default() -> Self {
		Self::new()
	}
}

impl Drop for Arena {
	fn drop(&mut self) {
		// SAFETY: `&mut self` proves every allocation is dead.
		unsafe { release(self.region.get(), self.resident_bytes()) };
		let mut node = self.prev.get();
		while let Some(chunk) = node {
			// SAFETY: every chunk in the chain came from `Box::into_non_null` and has not been freed.
			let chunk = *unsafe { std::boxed::Box::from_non_null(chunk) };
			node = chunk.prev;
			// SAFETY: as above; every allocation from the chunk is dead.
			unsafe { release(chunk.region, chunk.used) };
		}
	}
}

unsafe impl Allocator for &Arena {
	#[inline]
	fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
		if layout.size() == 0 {
			return self.empty(layout.align()).ok_or(AllocError);
		}
		self.bump(layout).ok_or(AllocError)
	}

	#[inline]
	unsafe fn deallocate(&self, _ptr: NonNull<u8>, _layout: Layout) {
		// Bump allocator: individual deallocation is a no-op.
	}

	#[inline]
	unsafe fn grow(
		&self,
		ptr: NonNull<u8>,
		old_layout: Layout,
		new_layout: Layout,
	) -> Result<NonNull<[u8]>, AllocError> {
		if new_layout.size() == 0 {
			// Zero-sized: `ptr` holds nothing to copy, so hand back a fresh empty allocation.
			return self.empty(new_layout.align()).ok_or(AllocError);
		}
		if old_layout.size() == 0 {
			// `ptr` is the empty allocation handed out for a zero-sized request; nothing to copy.
			return self.bump(new_layout).ok_or(AllocError);
		}
		debug_assert!(new_layout.size() >= old_layout.size(), "grow must not shrink");
		let region = self.region.get();
		let addr = ptr.as_ptr() as usize;
		let base = region.base.as_ptr() as usize;
		let offset = addr.wrapping_sub(base);
		let old_end = offset.wrapping_add(old_layout.size());
		let new_end = offset.wrapping_add(new_layout.size());
		let in_region = offset < region.size;
		if in_region && new_layout.align() <= old_layout.align() {
			let extends_cursor = old_end == self.cursor.get() && new_end <= self.limit.get();
			let extends_frontier = self.frontier.get() == Some(old_end) && new_end <= region.size;
			if extends_cursor || extends_frontier {
				#[cfg(windows)]
				if new_end > self.committed.get() && !self.commit_to(new_end) {
					return Err(AllocError);
				}
				if extends_cursor {
					self.cursor.set(new_end);
				} else {
					self.frontier.set(Some(new_end));
				}
				return Ok(NonNull::slice_from_raw_parts(ptr, new_layout.size()));
			}
		}
		let new = self.bump(new_layout).ok_or(AllocError)?;
		// SAFETY: `ptr` holds `old_layout.size()` initialised bytes; `new` has room for at least that
		// many; the regions do not overlap, as `ptr` is only marked vacated below.
		unsafe {
			ptr.copy_to_nonoverlapping(new.cast::<u8>(), old_layout.size());
		}
		if in_region
			&& self.region.get().base == region.base
			&& old_layout.size() >= SMALLEST_VACATED
			&& old_layout.size() > self.vacated_bytes()
		{
			self.fill_vacated(offset, old_end);
		}
		Ok(new)
	}

	#[inline]
	unsafe fn shrink(
		&self,
		ptr: NonNull<u8>,
		old_layout: Layout,
		new_layout: Layout,
	) -> Result<NonNull<[u8]>, AllocError> {
		debug_assert!(new_layout.size() <= old_layout.size(), "shrink must not grow");
		if !(ptr.as_ptr() as usize).is_multiple_of(new_layout.align()) {
			let new = self.allocate(new_layout)?;
			// SAFETY: `ptr` holds at least `new_layout.size()` initialised bytes; `new` has room for them and is a fresh
			// allocation, so the regions do not overlap.
			unsafe { ptr.copy_to_nonoverlapping(new.cast::<u8>(), new_layout.size()) };
			return Ok(new);
		}
		let region = self.region.get();
		let offset = (ptr.as_ptr() as usize).wrapping_sub(region.base.as_ptr() as usize);
		let old_end = offset.wrapping_add(old_layout.size());
		let new_end = offset.wrapping_add(new_layout.size());
		if offset < region.size && old_end == self.cursor.get() {
			self.resident.set(self.resident_bytes());
			self.cursor.set(new_end);
		} else if offset < region.size && self.frontier.get() == Some(old_end) {
			self.resident.set(self.resident_bytes());
			self.frontier.set(Some(new_end));
		}
		Ok(NonNull::slice_from_raw_parts(ptr, new_layout.size()))
	}
}

#[cfg(test)]
mod test {
	use crate::{Arena, BLOCK_ALIGN, INITIAL_COMMIT, MAX_BLOCK_SIZE, commit_target, vm};
	use std::alloc::{Allocator, Layout};

	/// A growing arena over a chunk from the global allocator, which unlike a reservation is only `CHUNK_ALIGN` aligned
	/// and small enough to outgrow. This is what [`Arena::new`] builds where nothing can be reserved.
	fn growing(size: usize) -> Arena {
		let region = Arena::heap_chunk(size, crate::CHUNK_ALIGN).unwrap();
		Arena::from_region(region)
	}

	#[test]
	fn commit_target_covers_the_request_and_doubles() {
		let size = MAX_BLOCK_SIZE;
		// Nothing committed yet: take the initial slab, even for a one byte write.
		assert_eq!(commit_target(1, 0, size), INITIAL_COMMIT);
		// Doubling, once the initial slab is outgrown.
		assert_eq!(commit_target(INITIAL_COMMIT + 1, INITIAL_COMMIT, size), INITIAL_COMMIT * 2);
		// A request larger than double wins over doubling.
		assert_eq!(commit_target(9 << 20, 1 << 20, size), 9 << 20);
		// Never past the end of the region, even when doubling would overshoot.
		assert_eq!(commit_target(size, size - 1, size), size);
		// A region smaller than the initial slab commits only what it has.
		assert_eq!(commit_target(64, 0, 128), 128);
		// ...but the request still wins, so the committed range always covers what was handed out.
		assert_eq!(commit_target(size, 0, size), size);
	}

	#[test]
	fn base_is_4gib_aligned() {
		if !vm::RESERVABLE {
			return;
		}
		let arena = Arena::new();
		assert!((arena.base_ptr().as_ptr() as usize).is_multiple_of(BLOCK_ALIGN));
		let fixed = Arena::with_capacity(4096);
		assert!((fixed.base_ptr().as_ptr() as usize).is_multiple_of(BLOCK_ALIGN));
	}

	#[test]
	fn ptr_low_32_equals_offset() {
		let arena = Arena::new();
		let base = arena.base_ptr().as_ptr() as usize;
		let layout = Layout::array::<u32>(2).unwrap();
		let alloc = (&arena).allocate(layout).unwrap();
		let data = alloc.as_ptr() as *mut u8 as usize;
		let offset = data - base;
		assert!(offset <= MAX_BLOCK_SIZE);
		if vm::RESERVABLE {
			// A 4 GiB aligned base puts the region offset in the low 32 bits of every pointer into it.
			assert_eq!(arena.transfer_base(), Some(base));
			assert_eq!(data as u32 as usize, offset, "ptr low 32 bits must equal arena offset");
		} else if cfg!(target_pointer_width = "64") {
			// wasm64: linear memory may exceed 4 GiB and nothing constrains a pointer's upper half.
			assert_eq!(arena.transfer_base(), None);
		} else {
			// Nothing to align, and no need: a 32 bit pointer already is the offset a binding layer reads, into the
			// whole address space (linear memory, on wasm32) rather than the region.
			assert_eq!(arena.transfer_base(), Some(0));
			assert_eq!(data as u32 as usize, data);
		}
	}

	#[test]
	fn an_unaligned_region_promises_no_offsets() {
		// The shape a 64 bit target with nothing to reserve is stuck with, and the one a failed reservation falls back
		// to: a single chunk, but from the global allocator, so its base has none of the alignment offsets need.
		let arena = growing(1024);
		if cfg!(target_pointer_width = "64") {
			assert_eq!(arena.transfer_base(), None);
		} else {
			assert_eq!(arena.transfer_base(), Some(0));
		}
	}

	#[test]
	fn over_aligned_allocation_is_aligned() {
		// A chunk from the global allocator is only CHUNK_ALIGN aligned, so an allocation wanting more has to be padded
		// to an absolute boundary, not to an offset within the chunk.
		let arena = growing(INITIAL_COMMIT);
		let _ = (&arena).allocate(Layout::from_size_align(1, 1).unwrap()).unwrap();
		let a = (&arena).allocate(Layout::from_size_align(64, 64).unwrap()).unwrap();
		assert_eq!(a.as_ptr() as *mut u8 as usize % 64, 0);
	}

	#[test]
	fn bump_alignment_and_accounting() {
		let arena = Arena::new();
		let base = arena.base_ptr().as_ptr() as usize;
		// A 1-byte alloc followed by an 8-aligned alloc: the second must be padded to 8-byte alignment.
		let a = (&arena).allocate(Layout::from_size_align(1, 1).unwrap()).unwrap();
		assert_eq!(a.as_ptr() as *mut u8 as usize - base, 0);
		let b = (&arena).allocate(Layout::from_size_align(8, 8).unwrap()).unwrap();
		assert_eq!((b.as_ptr() as *mut u8 as usize - base) % 8, 0);
		assert!(arena.used_bytes() >= 16);
	}

	#[test]
	fn zero_sized_allocation_points_into_the_region() {
		let arena = Arena::new();
		let a = (&arena).allocate(Layout::from_size_align(0, 4).unwrap()).unwrap();
		assert_eq!(a.len(), 0);
		// A zero-sized allocation must still be an aligned interior pointer, so its low 32 bits are a valid offset.
		let offset = a.as_ptr() as *mut u8 as usize - arena.base_ptr().as_ptr() as usize;
		assert_eq!(offset, 0);
		assert_eq!(a.as_ptr() as *mut u8 as usize % 4, 0);
		if vm::RESERVABLE {
			assert_eq!(a.as_ptr() as *mut u8 as usize as u32 as usize, offset);
		}
	}

	#[test]
	fn growing_a_zero_sized_allocation_stays_empty() {
		let arena = Arena::new();
		let zst = Layout::from_size_align(0, 1).unwrap();
		let a = (&arena).allocate(zst).unwrap();
		// Growing zero bytes to zero bytes must not touch the cursor nor dereference the empty allocation.
		let b = unsafe { (&arena).grow(a.cast::<u8>(), zst, zst) }.unwrap();
		assert_eq!(b.len(), 0);
		assert_eq!(arena.used_bytes(), 0);
		// Growing from zero bytes to a real allocation copies nothing and bumps from the region.
		let c = unsafe { (&arena).grow(b.cast::<u8>(), zst, Layout::from_size_align(32, 8).unwrap()) }.unwrap();
		assert_eq!(c.len(), 32);
		assert_eq!(c.as_ptr() as *mut u8 as usize, arena.base_ptr().as_ptr() as usize);
	}

	#[test]
	fn from_raw_parts_over_borrowed_memory_never_frees() {
		let backing = Arena::with_capacity(8192);
		let backing_cap = backing.capacity();
		let borrowed = unsafe { Arena::from_raw_parts(backing.base_ptr(), 4096) };
		let a = (&borrowed).allocate(Layout::from_size_align(256, 1).unwrap()).unwrap();
		assert_eq!(a.len(), 256);
		// Borrowed memory is exactly as big as the caller says, so the arena must not grow past it.
		assert!((&borrowed).allocate(Layout::from_size_align(8192, 1).unwrap()).is_err());
		drop(borrowed);
		// `backing` owns the memory, so dropping the borrow left it alone: it still hands out bytes, and they are still
		// writable. Capacity is at least 8192 (the requested hint).
		assert_eq!(backing.capacity(), backing_cap, "capacity unchanged after dropping borrow");
		assert!(backing_cap >= 8192, "capacity is at least the requested hint");
		let b = (&backing).allocate(Layout::from_size_align(backing_cap, 1).unwrap()).unwrap();
		// SAFETY: the allocation is live and exclusively owned here.
		unsafe { b.cast::<u8>().write_bytes(0x44, backing_cap) };
	}

	#[test]
	fn tiny_alloc_commits_little_physical_memory() {
		if !vm::RESERVABLE {
			return;
		}
		let arena = Arena::new();
		let _ = (&arena).allocate(Layout::new::<u64>()).unwrap();
		assert!(arena.used_bytes() < 4096, "tiny alloc used {} bytes", arena.used_bytes());
		assert!(arena.capacity() >= MAX_BLOCK_SIZE - 16);
	}

	#[test]
	fn many_live_arenas_reserve_without_exhausting_memory() {
		// Reserving must not charge real memory (Windows has no overcommit), so a test binary's worth of concurrently
		// live full-size arenas has to fit.
		let arenas: Vec<Arena> = (0..64).map(|_| Arena::new()).collect();
		for arena in &arenas {
			let a = (&arena).allocate(Layout::from_size_align(64, 8).unwrap()).unwrap();
			// SAFETY: 64 bytes were just handed out for exclusive use.
			unsafe { a.cast::<u8>().write_bytes(0xAB, 64) };
		}
		assert_eq!(arenas.len(), 64);
	}

	#[test]
	fn allocation_spanning_many_pages_is_usable() {
		let arena = Arena::with_capacity(8 * 1024 * 1024);
		let layout = Layout::from_size_align(4 * 1024 * 1024, 8).unwrap();
		let a = (&arena).allocate(layout).unwrap();
		// SAFETY: the allocation is live and exclusively owned here.
		unsafe { a.cast::<u8>().write_bytes(0xCD, layout.size()) };
		// SAFETY: ditto; every byte was just initialised.
		let bytes = unsafe { a.as_ref() };
		assert!(bytes.iter().all(|b| *b == 0xCD));
	}

	#[test]
	fn borrowed_arena_exhaustion_returns_alloc_error() {
		let backing = Arena::new();
		let borrowed = unsafe { Arena::from_raw_parts(backing.base_ptr(), 128) };
		assert!((&borrowed).allocate(Layout::from_size_align(64, 1).unwrap()).is_ok());
		assert!((&borrowed).allocate(Layout::from_size_align(128, 1).unwrap()).is_err());
	}

	#[test]
	fn with_capacity_is_a_growable_hint() {
		let arena = Arena::with_capacity(128);
		let initial = arena.capacity();
		assert!((&arena).allocate(Layout::from_size_align(initial, 1).unwrap()).is_ok());
		assert!((&arena).allocate(Layout::from_size_align(1, 1).unwrap()).is_ok());
		assert!(arena.capacity() > initial, "the arena added a chunk when the initial region filled");
		assert_eq!(arena.used_bytes(), initial + 1);
	}

	#[test]
	fn capacity_hints_use_reusable_size_classes() {
		if !vm::RESERVABLE {
			return;
		}
		let above_initial = Arena::with_capacity(INITIAL_COMMIT + 1);
		let next_class = Arena::with_capacity(INITIAL_COMMIT * 2);
		assert_eq!(above_initial.capacity(), INITIAL_COMMIT * 2);
		assert_eq!(above_initial.capacity(), next_class.capacity());
	}

	#[test]
	fn growing_the_last_allocation_extends_it_in_place() {
		let arena = Arena::new();
		let old = Layout::from_size_align(64, 8).unwrap();
		let a = (&arena).allocate(old).unwrap();
		let new = Layout::from_size_align(4096, 8).unwrap();
		let b = unsafe { (&arena).grow(a.cast::<u8>(), old, new) }.unwrap();
		assert_eq!(a.as_ptr() as *mut u8, b.as_ptr() as *mut u8, "the last allocation grows without moving");
		assert_eq!(arena.used_bytes(), 4096, "growing in place strands nothing");
	}

	fn words(count: usize) -> Layout {
		Layout::array::<u64>(count).unwrap()
	}

	fn grow_elsewhere(arena: &Arena, old: Layout, new: Layout) -> usize {
		let block = arena.allocate(old).unwrap().cast::<u8>();
		let _latest = arena.allocate(words(1)).unwrap();
		// SAFETY: `block` was allocated by this arena with `old`.
		let moved = unsafe { arena.grow(block, old, new) }.unwrap().cast::<u8>();
		assert_ne!(moved, block);
		block.as_ptr() as usize
	}

	#[test]
	fn allocations_fill_storage_left_by_growth() {
		let arena = &Arena::new();
		let vacated = grow_elsewhere(arena, words(16), words(32));
		let used = arena.used_bytes();
		for index in 0..16 {
			assert_eq!(arena.allocate(words(1)).unwrap().cast::<u8>().as_ptr() as usize, vacated + index * 8);
		}
		assert_eq!(arena.used_bytes(), used);
		let _ = arena.allocate(words(1)).unwrap();
		assert_eq!(arena.used_bytes(), used + 8);
	}

	#[test]
	fn a_request_too_large_for_vacated_storage_leaves_it_usable() {
		let arena = &Arena::new();
		let vacated = grow_elsewhere(arena, words(16), words(32));
		let used = arena.used_bytes();
		let byte = arena.allocate(Layout::new::<u8>()).unwrap().cast::<u8>();
		let large = arena.allocate(words(16)).unwrap().cast::<u8>();
		let word = arena.allocate(words(1)).unwrap().cast::<u8>();
		assert_eq!(byte.as_ptr() as usize, vacated);
		assert!(large.as_ptr() as usize >= vacated + 128);
		assert_eq!(word.as_ptr() as usize, vacated + align_of::<u64>());
		assert_eq!(arena.used_bytes(), used + 128);
	}

	#[test]
	fn growth_extends_into_vacated_storage() {
		let arena = &Arena::new();
		let vacated = grow_elsewhere(arena, words(16), words(32));
		let used = arena.used_bytes();
		let block = arena.allocate(words(2)).unwrap().cast::<u8>();
		// SAFETY: `block` was allocated by this arena with `words(2)`.
		let grown = unsafe { arena.grow(block, words(2), words(16)) }.unwrap().cast::<u8>();
		assert_eq!(grown, block);
		assert_eq!(grown.as_ptr() as usize, vacated);
		assert_eq!(arena.used_bytes(), used);
		let _ = arena.allocate(words(1)).unwrap();
		assert_eq!(arena.used_bytes(), used + 8);
	}

	#[test]
	fn the_furthest_allocation_resizes_in_place_while_vacated_storage_fills() {
		let arena = &Arena::new();
		grow_elsewhere(arena, words(16), words(32));
		let furthest = arena.allocate(words(20)).unwrap().cast::<u8>();
		let _filler = arena.allocate(words(1)).unwrap();
		let used = arena.used_bytes();
		// SAFETY: `furthest` was allocated by this arena with `words(20)`.
		let grown = unsafe { arena.grow(furthest, words(20), words(40)) }.unwrap().cast::<u8>();
		assert_eq!(grown, furthest);
		assert_eq!(arena.used_bytes(), used + 160);
		// SAFETY: `grown` now has the layout `words(40)`.
		let shrunk = unsafe { arena.shrink(grown, words(40), words(10)) }.unwrap().cast::<u8>();
		assert_eq!(shrunk, furthest);
		assert_eq!(arena.used_bytes(), used - 80);
	}

	#[test]
	fn vacated_storage_is_dropped_when_a_chunk_is_added() {
		let arena = &growing(1024);
		grow_elsewhere(arena, words(16), words(32));
		let large = arena.allocate(words(1024)).unwrap().cast::<u8>().as_ptr() as usize;
		let word = arena.allocate(words(1)).unwrap().cast::<u8>().as_ptr() as usize;
		assert_eq!(word, large + 8192);
	}

	#[test]
	fn growing_into_a_new_chunk_keeps_the_new_storage_exclusive() {
		let arena = &growing(1024);
		let block = arena.allocate(words(16)).unwrap().cast::<u8>();
		// SAFETY: `block` was allocated by this arena with `words(16)`.
		let grown = unsafe { arena.grow(block, words(16), words(1024)) }.unwrap();
		let moved = grown.cast::<u8>().as_ptr() as usize;
		let word = arena.allocate(words(1)).unwrap().cast::<u8>().as_ptr() as usize;
		assert_eq!(word, moved + 8192);
	}

	#[test]
	fn a_failed_allocation_leaves_vacated_storage_usable() {
		let backing = Arena::new();
		let block = (&backing).allocate(words(64)).unwrap().cast::<u8>();
		// SAFETY: `block` is 512 live bytes at the base of `backing`, which outlives `borrowed`.
		let borrowed = &unsafe { Arena::from_raw_parts(block, 512) };
		let vacated = grow_elsewhere(borrowed, words(16), words(32));
		assert!(borrowed.allocate(words(64)).is_err());
		assert_eq!(borrowed.allocate(words(1)).unwrap().cast::<u8>().as_ptr() as usize, vacated);
	}

	#[test]
	fn the_furthest_allocation_never_grows_past_the_region() {
		let backing = Arena::new();
		let block = (&backing).allocate(words(64)).unwrap().cast::<u8>();
		// SAFETY: `block` is 512 live bytes at the base of `backing`, which outlives `borrowed`.
		let borrowed = &unsafe { Arena::from_raw_parts(block, 512) };
		grow_elsewhere(borrowed, words(16), words(32));
		let _filler = borrowed.allocate(words(2)).unwrap();
		let furthest = borrowed.allocate(words(15)).unwrap().cast::<u8>();
		assert_eq!(borrowed.used_bytes(), 512);
		// SAFETY: `furthest` was allocated by this arena with `words(15)`.
		assert!(unsafe { borrowed.grow(furthest, words(15), words(16)) }.is_err());
		assert_eq!(borrowed.used_bytes(), 512);
	}

	#[test]
	fn interleaved_growth_preserves_contents() {
		for arena in [Arena::new(), growing(1024)] {
			let mut lists: Vec<Vec<u64, &Arena>> = (0..8).map(|_| Vec::new_in(&arena)).collect();
			for value in 0..500 {
				for (index, list) in lists.iter_mut().enumerate() {
					if value % (index as u64 + 1) == 0 {
						list.push(value * 8 + index as u64);
					}
				}
			}
			for (index, list) in lists.iter().enumerate() {
				let index = index as u64;
				let expected = (0..500).filter(|value| value % (index + 1) == 0).map(|value| value * 8 + index);
				assert!(list.iter().copied().eq(expected), "list {index} was overwritten");
			}
		}
	}

	#[test]
	fn reset_forgets_vacated_storage() {
		let mut arena = growing(1024);
		let base = arena.base_ptr();
		grow_elsewhere(&arena, words(16), words(32));
		arena.reset();
		assert_eq!((&arena).allocate(words(128)).unwrap().cast::<u8>(), base);
		assert_eq!(arena.used_bytes(), 1024);
		assert_eq!(arena.capacity(), 1024);
	}

	#[test]
	fn reset_from_an_added_chunk_restores_the_first_limit() {
		let mut arena = growing(1024);
		let _ = (&arena).allocate(words(1024)).unwrap();
		grow_elsewhere(&arena, words(16), words(32));
		arena.reset();
		let _ = (&arena).allocate(words(128)).unwrap();
		assert_eq!(arena.capacity(), 1024);
		let _ = (&arena).allocate(words(1)).unwrap();
		assert!(arena.capacity() > 1024);
	}

	#[test]
	fn a_growing_arena_adds_chunks_and_keeps_counting() {
		let arena = growing(1024);
		let layout = Layout::from_size_align(256, 8).unwrap();
		let allocs: Vec<_> = (0..64)
			.map(|_| {
				let a = (&arena).allocate(layout).unwrap();
				// SAFETY: the allocation is live and exclusively owned here.
				unsafe { a.cast::<u8>().write_bytes(0xEE, layout.size()) };
				a
			})
			.collect();
		assert!(arena.capacity() > 1024, "the arena outgrew its first chunk");
		assert_eq!(arena.used_bytes(), 64 * 256, "allocations in retired chunks are still counted");
		if cfg!(target_pointer_width = "64") {
			assert_eq!(arena.transfer_base(), None, "more than one chunk leaves nothing for offsets to be relative to");
		} else {
			assert_eq!(arena.transfer_base(), Some(0), "a 32 bit pointer is its own offset whatever the chunking");
		}
		// Every allocation from every chunk is still live and holds what was written to it.
		for a in &allocs {
			// SAFETY: each allocation is live and every byte was initialised above.
			assert!(unsafe { a.as_ref() }.iter().all(|b| *b == 0xEE));
		}
	}

	#[test]
	fn a_growing_arena_serves_an_allocation_larger_than_a_chunk() {
		let arena = growing(1024);
		let layout = Layout::from_size_align(3 * 1024 * 1024, 8).unwrap();
		let a = (&arena).allocate(layout).unwrap();
		// SAFETY: the allocation is live and exclusively owned here.
		unsafe { a.cast::<u8>().write_bytes(0x11, layout.size()) };
		assert!(arena.capacity() >= layout.size());
	}

	#[test]
	fn growth_stops_at_the_offset_budget() {
		let arena = growing(1024);
		// A request that cannot fit within MAX_BLOCK_SIZE has to fail rather than hand out an offset too big for a u32.
		assert!((&arena).allocate(Layout::from_size_align(MAX_BLOCK_SIZE, 8).unwrap()).is_err());
		// The arena is untouched and still usable.
		assert!((&arena).allocate(Layout::from_size_align(64, 8).unwrap()).is_ok());
	}

	#[test]
	fn reset_rewinds_to_the_first_chunk() {
		let mut arena = growing(1024);
		let layout = Layout::from_size_align(256, 8).unwrap();
		for _ in 0..64 {
			let _ = (&arena).allocate(layout).unwrap();
		}
		assert!(arena.capacity() > 1024, "the arena outgrew its first chunk");
		arena.reset();
		assert_eq!(arena.used_bytes(), 0);
		assert_eq!(arena.capacity(), 1024, "chunks added since construction are freed");
		// Still usable, from the top of the first chunk.
		let a = (&arena).allocate(layout).unwrap();
		assert_eq!(a.as_ptr() as *mut u8, arena.base_ptr().as_ptr());
	}

	#[test]
	fn reset_reuses_the_backing_region() {
		let mut arena = Arena::with_capacity(2 * 1024 * 1024);
		let base = arena.base_ptr();
		let layout = Layout::from_size_align(1 << 20, 8).unwrap();
		let a = (&arena).allocate(layout).unwrap();
		// SAFETY: the allocation is live and exclusively owned here.
		unsafe { a.cast::<u8>().write_bytes(0x22, layout.size()) };
		arena.reset();
		assert_eq!(arena.used_bytes(), 0);
		assert_eq!(arena.base_ptr(), base, "reset keeps the backing region");
		// The bytes are handed out again, and are still writable: a committed page stays committed.
		let b = (&arena).allocate(layout).unwrap();
		assert_eq!(b.as_ptr() as *mut u8, base.as_ptr());
		// SAFETY: the allocation is live and exclusively owned here.
		unsafe { b.cast::<u8>().write_bytes(0x33, layout.size()) };
	}

	#[test]
	fn shrink_latest_allocation_rewinds_cursor_but_not_resident() {
		let arena = Arena::new();
		let old = Layout::from_size_align(256, 8).unwrap();
		let new = Layout::from_size_align(64, 8).unwrap();
		let block = (&arena).allocate(old).unwrap();
		let used = arena.used_bytes();
		// SAFETY: `block` was allocated by this arena with `old`.
		let shrunk = unsafe { (&arena).shrink(block.cast::<u8>(), old, new) }.unwrap();
		assert_eq!(shrunk.cast::<u8>(), block.cast::<u8>());
		assert_eq!(shrunk.len(), 64);
		assert_eq!(arena.used_bytes(), used - 192);
		assert_eq!(arena.resident_bytes(), used);
	}

	#[test]
	fn shrink_earlier_allocation_keeps_cursor() {
		let arena = Arena::new();
		let old = Layout::from_size_align(64, 8).unwrap();
		let new = Layout::from_size_align(16, 8).unwrap();
		let earlier = (&arena).allocate(old).unwrap();
		let _later = (&arena).allocate(old).unwrap();
		let used = arena.used_bytes();
		// SAFETY: `earlier` was allocated by this arena with `old`.
		let shrunk = unsafe { (&arena).shrink(earlier.cast::<u8>(), old, new) }.unwrap();
		assert_eq!(shrunk.cast::<u8>(), earlier.cast::<u8>());
		assert_eq!(arena.used_bytes(), used);
	}

	#[test]
	fn shrink_to_stricter_alignment_moves_and_copies() {
		let arena = Arena::new();
		let _pad = (&arena).allocate(Layout::from_size_align(1, 1).unwrap()).unwrap();
		let old = Layout::from_size_align(64, 1).unwrap();
		let new = Layout::from_size_align(32, 64).unwrap();
		let block = (&arena).allocate(old).unwrap().cast::<u8>();
		assert!(!(block.as_ptr() as usize).is_multiple_of(64));
		// SAFETY: `block` is a live 64 byte allocation owned here.
		unsafe { block.write_bytes(0x5a, 64) };
		// SAFETY: `block` was allocated by this arena with `old`.
		let moved = unsafe { (&arena).shrink(block, old, new) }.unwrap().cast::<u8>();
		assert!((moved.as_ptr() as usize).is_multiple_of(64));
		// SAFETY: `moved` holds the 32 bytes copied from `block`.
		assert!(unsafe { std::slice::from_raw_parts(moved.as_ptr(), 32) }.iter().all(|&byte| byte == 0x5a));
	}
}
