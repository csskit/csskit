use crate::{
	BaselineStatus, BrowserSupport, FeatureId, NamedBrowserVersion,
	data::{
		BASELINE_STATUSES, BROWSER_SUPPORTS, BROWSER_VERSIONS, CSS_FEATURES, GROUPS, LIST_OFFSETS, LISTS, POPULARITIES,
		SEGMENT_OFFSETS, SEGMENTS, SPECS, TEXT_DEFLATED, TEXT_OFFSETS, WEB_FEATURES,
	},
};
#[cfg(feature = "browserslist")]
use browserslist::{Error, Opts, resolve};
use chrono::NaiveDate;
use core::fmt;
use std::sync::LazyLock;

/// A web-features compat key, such as `css.properties.display`, and its support data.
///
/// Every `CSSFeature` lives in this crate's feature table, which is how it knows its own [FeatureId], so it is only
/// handed out by reference and compares by identity.
pub struct CSSFeature {
	pub(crate) web_feature: u16,
	pub(crate) support: u16,
	pub(crate) popularity: u16,
	pub(crate) baseline: u8,
}

const _: () = assert!(size_of::<CSSFeature>() == 8);

impl PartialEq for CSSFeature {
	fn eq(&self, other: &Self) -> bool {
		core::ptr::eq(self, other)
	}
}

impl Eq for CSSFeature {}

impl fmt::Debug for CSSFeature {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_tuple("CSSFeature").field(&self.id()).finish()
	}
}

pub(crate) struct WebFeature {
	pub(crate) name: u16,
	pub(crate) description: u16,
	pub(crate) spec: u16,
	pub(crate) groups: u16,
	pub(crate) caniuse: u16,
}

pub(crate) struct Collection {
	pub(crate) name: u16,
	pub(crate) members: u16,
}

pub(crate) fn segment(index: u16) -> &'static str {
	let index = usize::from(index);
	&SEGMENTS[SEGMENT_OFFSETS[index] as usize..SEGMENT_OFFSETS[index + 1] as usize]
}

static TEXT: LazyLock<Box<str>> = LazyLock::new(|| {
	let text = miniz_oxide::inflate::decompress_to_vec(TEXT_DEFLATED).expect("feature text inflates");
	String::from_utf8(text).expect("feature text is UTF-8").into_boxed_str()
});

fn text(index: u16) -> &'static str {
	let index = usize::from(index);
	&TEXT[TEXT_OFFSETS[index] as usize..TEXT_OFFSETS[index + 1] as usize]
}

fn list(index: u16) -> &'static [u16] {
	let index = usize::from(index);
	&LISTS[LIST_OFFSETS[index] as usize..LIST_OFFSETS[index + 1] as usize]
}

#[derive(Debug, Clone)]
pub struct CompatibilityResult {
	pub is_supported: bool,
	pub unsupported_browsers: Vec<String>,
	pub supported_browsers: Vec<String>,
}

impl CSSFeature {
	pub fn by_feature_name(name: &str) -> Option<&'static CSSFeature> {
		CSS_FEATURES.binary_search_by(|feature| feature.id().cmp_str(name)).ok().map(|index| &CSS_FEATURES[index])
	}

	pub fn by_property_name(name: &str) -> Option<&'static CSSFeature> {
		Self::by_feature_name(&format!("css.properties.{name}"))
	}

	/// The ID of the feature.
	pub fn id(&self) -> FeatureId {
		let offset = (self as *const Self).addr() - CSS_FEATURES.as_ptr().addr();
		FeatureId((offset / size_of::<Self>()) as u16)
	}

	fn web_feature(&self) -> &'static WebFeature {
		&WEB_FEATURES[usize::from(self.web_feature)]
	}

	/// A friendly, human-readable name of the feature.
	pub fn name(&self) -> &'static str {
		text(self.web_feature().name)
	}

	/// A description for this feature.
	pub fn description(&self) -> &'static str {
		text(self.web_feature().description)
	}

	/// A URL to the CSS specification that includes this feature, or an empty string when it has none.
	pub fn spec(&self) -> &'static str {
		text(SPECS[usize::from(self.web_feature().spec)].name)
	}

	/// The groups this feature is part of.
	pub fn groups(&self) -> impl Iterator<Item = &'static str> {
		list(self.web_feature().groups).iter().map(|&group| text(GROUPS[usize::from(group)].name))
	}

	/// The CanIUse URLs available for this feature.
	pub fn caniuse(&self) -> impl Iterator<Item = &'static str> {
		list(self.web_feature().caniuse).iter().map(|&url| text(url))
	}

	/// The current BaselineStatus of this feature.
	pub fn baseline_status(&self) -> BaselineStatus {
		BASELINE_STATUSES[usize::from(self.baseline)]
	}

	/// The browsers that support this feature.
	pub fn browser_support(&self) -> BrowserSupport {
		let [chrome, chrome_android, edge, firefox, firefox_android, safari, safari_ios] =
			std::array::from_fn(|browser| {
				let version = BROWSER_SUPPORTS[usize::from(self.support)][browser];
				BROWSER_VERSIONS[browser][usize::from(version)]
			});
		BrowserSupport { chrome, chrome_android, edge, firefox, firefox_android, safari, safari_ios }
	}

	/// The percentage of web pages which use this feature, as reported by Chrome usage data.
	pub fn popularity(&self) -> f32 {
		POPULARITIES[usize::from(self.popularity)]
	}

	/// Check if a feature has Baseline support.
	///
	/// ```rust
	/// use css_feature_data::CSSFeature;
	/// assert_eq!(CSSFeature::by_property_name("word-break").is_some_and(|f| f.has_baseline_support()), true)
	/// ```
	pub fn has_baseline_support(&self) -> bool {
		matches!(self.baseline_status(), BaselineStatus::High { .. } | BaselineStatus::Low(_))
	}

	/// Check the earliest date this feature was supported as Baseline.
	///
	/// If BaselineStatus::Low, then that date will be returned.
	/// If BaselineStatus::High, then the low date will be returned.
	///
	/// ```rust
	/// use css_feature_data::CSSFeature;
	/// use chrono::NaiveDate;
	/// assert_eq!(CSSFeature::by_property_name("word-break").map(|f| f.baseline_supported_since()), Some(NaiveDate::from_ymd_opt(2015,07,29)));
	/// ```
	pub fn baseline_supported_since(&self) -> Option<NaiveDate> {
		match self.baseline_status() {
			BaselineStatus::High { low_since, .. } | BaselineStatus::Low(low_since) => Some(low_since),
			_ => None,
		}
	}

	/// Get all CSS properties in the same groups as this one
	pub fn group_siblings(&self) -> impl Iterator<Item = &'static CSSFeature> {
		list(self.web_feature().groups).iter().flat_map(|&group| members(&GROUPS[usize::from(group)]))
	}

	/// Get all CSS properties in the same specification as this one
	pub fn spec_siblings(&self) -> impl Iterator<Item = &'static CSSFeature> {
		members(&SPECS[usize::from(self.web_feature().spec)])
	}

	/// Check if a CSS property is supported across browsers specified by a browserslist query
	#[cfg(feature = "browserslist")]
	pub fn supports_browserslist(
		&self,
		browserslist_query: &[&str],
		opts: &Opts,
	) -> Result<CompatibilityResult, Error> {
		let browsers = resolve(browserslist_query, opts)?;
		let mut supported_browsers = Vec::new();
		let mut unsupported_browsers = Vec::new();
		let support = self.browser_support();

		for browser in browsers {
			let str = format!("{} {}", browser.name(), browser.version());
			let named_browser = NamedBrowserVersion::try_from(browser);
			if named_browser.is_ok_and(|ver| support.supports(ver)) {
				supported_browsers.push(str);
			} else {
				unsupported_browsers.push(str);
			}
		}
		Ok(CompatibilityResult {
			is_supported: unsupported_browsers.is_empty(),
			unsupported_browsers,
			supported_browsers,
		})
	}

	pub fn supports(&self, browser: NamedBrowserVersion) -> bool {
		self.browser_support().supports(browser)
	}
}

fn members(collection: &'static Collection) -> impl Iterator<Item = &'static CSSFeature> {
	list(collection.members).iter().map(|&member| &CSS_FEATURES[usize::from(member)])
}

pub trait ToCSSFeature {
	fn to_css_feature(&self) -> Option<&'static CSSFeature>;
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::BrowserVersion;

	#[test]
	fn test_is_baseline_supported() {
		let flex_wrap = CSSFeature::by_feature_name("css.properties.flex-wrap");
		assert!(flex_wrap.is_some_and(|f| f.has_baseline_support()));
	}

	#[test]
	fn every_feature_is_found_by_its_id() {
		for feature in CSS_FEATURES {
			let id = feature.id().to_string();
			assert_eq!(CSSFeature::by_feature_name(&id), Some(feature), "{id}");
		}
	}

	#[test]
	fn popularity_reads_chrome_usage() {
		let display = CSSFeature::by_property_name("display").unwrap();
		assert!(display.popularity() > 50.0, "{}", display.popularity());
		assert_eq!(CSSFeature::by_feature_name("css.at-rules.media.width").unwrap().popularity(), 0.0);
	}

	#[test]
	fn test_group_siblings() {
		let flex_wrap = CSSFeature::by_property_name("speak").unwrap();
		assert_eq!(
			flex_wrap.group_siblings().map(CSSFeature::id).collect::<Vec<_>>(),
			vec![
				"css.properties.speak",
				"css.properties.speak-as",
				"css.properties.speak-as.digits",
				"css.properties.speak-as.literal-punctuation",
				"css.properties.speak-as.no-punctuation",
				"css.properties.speak-as.normal",
				"css.properties.speak-as.spell-out"
			]
		);
	}

	#[test]
	fn browser_support_reads_each_browser() {
		let column_gap = CSSFeature::by_property_name("column-gap").unwrap();
		assert_eq!(
			column_gap.browser_support(),
			BrowserSupport {
				chrome: BrowserVersion(1, 0),
				chrome_android: BrowserVersion(18, 0),
				edge: BrowserVersion(12, 0),
				firefox: BrowserVersion(1, 5),
				firefox_android: BrowserVersion(4, 0),
				safari: BrowserVersion(3, 0),
				safari_ios: BrowserVersion(2, 0),
			}
		);
	}

	#[test]
	fn test_spec_siblings() {
		let display = CSSFeature::by_property_name("display").unwrap();
		assert_eq!(display.spec(), "https://drafts.csswg.org/css-display-3/#the-display-properties");
		let siblings = display.spec_siblings().map(|feature| feature.id().to_string()).collect::<Vec<_>>();
		assert!(siblings.iter().any(|id| id == "css.properties.display"), "{siblings:?}");
		assert!(siblings.iter().any(|id| id == "css.properties.display.block"), "{siblings:?}");
		assert!(siblings.is_sorted(), "{siblings:?}");
	}

	#[test]
	#[cfg(feature = "browserslist")]
	fn test_supports_browserslist_flex_wrap() {
		let compat = CSSFeature::by_property_name("flex-wrap")
			.unwrap()
			.supports_browserslist(&["Chrome >= 29", "Firefox >= 28", "Safari >= 9.1"], &Default::default())
			.unwrap();

		// flex-wrap should be fully supported in these modern browsers
		assert!(compat.is_supported, "flex-wrap should be supported");
		assert!(!compat.supported_browsers.is_empty(), "Should have supported browsers");
		assert!(compat.unsupported_browsers.is_empty(), "Should have no unsupported browsers for this query");
	}

	#[test]
	#[cfg(feature = "browserslist")]
	fn test_supports_browserslist_ranged() {
		let compat = CSSFeature::by_property_name("flex-wrap")
			.unwrap()
			.supports_browserslist(&["> 1%", "last 2 versions", "not dead", "ie 6"], &Default::default())
			.unwrap();

		// flex-wrap should be fully supported in these browsers
		assert!(!compat.is_supported, "flex-wrap should be supported");
		assert!(!compat.supported_browsers.is_empty(), "Should have supported browsers");
		assert!(!compat.unsupported_browsers.is_empty(), "Should have unsupported browsers");
		assert!(compat.unsupported_browsers.iter().any(|b| b == "ie 6"), "Includes IE6 in unsupported_browsers")
	}

	#[test]
	#[cfg(feature = "browserslist")]
	fn test_invalid_browserslist_query() {
		let result = CSSFeature::by_property_name("flex-wrap")
			.unwrap()
			.supports_browserslist(&["invalid browser query !@#$%"], &Default::default());

		assert!(result.is_err());
	}
}
