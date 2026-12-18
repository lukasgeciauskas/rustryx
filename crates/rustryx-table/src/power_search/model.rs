//! PowerSearch's data model, upstream `PowerSearch/types.ts`: the config
//! (fields and their operators), the value each operator takes, and the
//! filters a search holds.

use std::fmt;
use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window};

use rustryx_components_core::icon::IconSource;
use rustryx_components_core::search::{SearchItem, SearchSource};

/// A search over items, shared by the operators that use it.
pub type ValueSource = Rc<dyn SearchSource<SearchItem>>;
/// Renders an entity row (upstream `renderItem`).
pub type RenderEntityFn = Rc<dyn Fn(&SearchItem, &mut Window, &mut App) -> AnyElement>;
/// A custom value's editor: the value, its change, the placeholder and
/// whether it is disabled (upstream `Editor`).
pub type CustomEditorFn = Rc<
    dyn Fn(
        Option<SharedString>,
        Rc<dyn Fn(Option<SharedString>, &mut Window, &mut App)>,
        SharedString,
        bool,
        &mut Window,
        &mut App,
    ) -> AnyElement,
>;
/// A custom value's text (upstream `getString`).
pub type CustomTextFn = Rc<dyn Fn(&str) -> String>;

/// How a list value splits pasted text (upstream `OperatorTokenizationConfig`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tokenization {
    /// Upstream `regex`: the separators.
    pub pattern: Option<SharedString>,
    /// Upstream `sort`.
    pub sort: bool,
}

/// One choice of an `enum` value (upstream `EnumItem`).
#[derive(Clone, Debug, PartialEq)]
pub struct EnumItem {
    /// What the filter stores when this choice is picked.
    pub value: SharedString,
    /// The choice's visible label.
    pub label: SharedString,
    /// An icon shown before the label.
    pub icon: Option<IconSource>,
}

impl EnumItem {
    /// A choice storing `value` and showing `label`, with no icon.
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        EnumItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        }
    }

    /// Upstream `icon`.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

/// A relative date's unit (upstream `DateTimeRangePart.unit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelativeUnit {
    /// Seconds.
    Second,
    /// Minutes.
    Minute,
    /// Hours.
    Hour,
    /// Days.
    Day,
    /// Weeks (7 days).
    Week,
    /// Months (30 days).
    Month,
    /// Years (365 days).
    Year,
}

impl RelativeUnit {
    /// Upstream `SECONDS_BY_UNIT`: a month is 30 days and a year 365.
    pub fn seconds(self) -> i64 {
        match self {
            RelativeUnit::Second => 1,
            RelativeUnit::Minute => 60,
            RelativeUnit::Hour => 3_600,
            RelativeUnit::Day => 86_400,
            RelativeUnit::Week => 604_800,
            RelativeUnit::Month => 2_592_000,
            RelativeUnit::Year => 31_536_000,
        }
    }
}

/// One end of a date range (upstream `DateTimeRangePart`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DateTimeRangePart {
    /// Upstream `NOW`: the moment the range is resolved.
    Now,
    /// Upstream `ABSOLUTE`: a fixed instant.
    Absolute {
        /// The instant, in Unix seconds.
        unix_seconds: i64,
    },
    /// Upstream `RELATIVE`: an offset back from now.
    Relative {
        /// How many `unit`s back from now.
        back_value: i64,
        /// The offset's unit.
        unit: RelativeUnit,
        /// Upstream `anchorKey`: an app's name for the anchor; carried through, not resolved
        /// here.
        anchor_key: Option<SharedString>,
    },
}

impl DateTimeRangePart {
    /// Upstream `resolveDateTimeRangePart`: the instant, in Unix seconds.
    pub fn resolve(&self, now_seconds: f64) -> i64 {
        match self {
            DateTimeRangePart::Now => now_seconds.floor() as i64,
            DateTimeRangePart::Absolute { unix_seconds } => *unix_seconds,
            DateTimeRangePart::Relative {
                back_value, unit, ..
            } => (now_seconds - (*back_value * unit.seconds()) as f64).floor() as i64,
        }
    }
}

/// Upstream `DateTimeRange`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateTimeRange {
    /// Where the range begins.
    pub start: DateTimeRangePart,
    /// Where the range ends.
    pub end: DateTimeRangePart,
}

/// Upstream `DateRangeFilterPreset`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateRangePreset {
    /// The preset's label in the list, such as "Last 7 days".
    pub label: SharedString,
    /// The range the preset sets.
    pub value: DateTimeRange,
}

/// Upstream `RelativeDateFilterPreset`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelativeDatePreset {
    /// The preset's label in the list.
    pub label: SharedString,
    /// The relative date it sets, such as `3d_ago`.
    pub value: SharedString,
}

/// What an operator's value is and how it is edited (upstream
/// `OperatorValue`).
#[derive(Clone)]
pub enum OperatorValue {
    /// No value: `is true`, `is empty`.
    Empty,
    /// A string: a text field, or a typeahead over `search_source`.
    String {
        /// Upstream `searchSource`: suggestions, shown as a typeahead in place of a plain
        /// field.
        search_source: Option<ValueSource>,
        /// Upstream `isArbitraryStringAllowed`: text not among the suggestions is accepted.
        arbitrary_allowed: bool,
    },
    /// A list of strings: a tokenizer, with search over `search_source`.
    StringList {
        /// Upstream `searchSource`: suggestions for the tokenizer.
        search_source: Option<ValueSource>,
        /// Upstream `isArbitraryStringAllowed`: text not among the suggestions is accepted.
        arbitrary_allowed: bool,
        /// Upstream `tokenization`: how pasted text splits into tokens.
        tokenization: Option<Tokenization>,
    },
    /// A whole number.
    Integer {
        /// Upstream `minValue`: the smallest accepted number.
        min: Option<i64>,
        /// Upstream `maxValue`: the largest accepted number.
        max: Option<i64>,
        /// Upstream `units`: the unit shown after the number.
        units: Option<SharedString>,
    },
    /// A decimal number.
    Float {
        /// Upstream `minValue`: the smallest accepted number.
        min: Option<f64>,
        /// Upstream `maxValue`: the largest accepted number.
        max: Option<f64>,
        /// Upstream `units`: the unit shown after the number.
        units: Option<SharedString>,
    },
    /// A time of day, `HH:MM`.
    Time {
        /// Upstream `minValue`: the earliest accepted time, `HH:MM`.
        min: Option<SharedString>,
        /// Upstream `maxValue`: the latest accepted time, `HH:MM`.
        max: Option<SharedString>,
    },
    /// Upstream `isDateOnly`: unset or true, a calendar day (DEC-5).
    DateAbsolute {
        /// False: an instant with a time of day, edited with a date picker and a time field.
        date_only: Option<bool>,
    },
    /// A date relative to now, such as three days ago.
    DateRelative {
        /// Upstream `isPastAllowed`: past dates may be chosen; unset, they may.
        past_allowed: Option<bool>,
        /// Upstream `isFutureAllowed`: future dates may be chosen; unset, they may.
        future_allowed: Option<bool>,
    },
    /// A range between two dates.
    DateRange {
        /// Upstream `intervalDatePresets`: preset ranges, such as "Last 7 days".
        interval_presets: Vec<DateRangePreset>,
        /// Upstream `relativeDatePresets`: preset relative dates.
        relative_presets: Vec<RelativeDatePreset>,
    },
    /// One choice from a fixed list.
    Enum {
        /// The choices.
        values: Vec<EnumItem>,
    },
    /// Several choices from a fixed list.
    EnumList {
        /// The choices.
        values: Vec<EnumItem>,
    },
    /// A list of entities (people, teams), with search over `search_source`.
    EntityList {
        /// Upstream `searchSource`: where entities are searched.
        search_source: Option<ValueSource>,
        /// Upstream `isArbitraryStringAllowed`: text that matches no entity is accepted.
        arbitrary_allowed: bool,
        /// Upstream `tokenization`: how pasted text splits into tokens.
        tokenization: Option<Tokenization>,
        /// Upstream `renderItem`: draws an entity in the suggestions.
        render_item: Option<RenderEntityFn>,
    },
    /// An editor the app supplies.
    Custom {
        /// Upstream `Editor`: builds the editor.
        editor: CustomEditorFn,
        /// Turns the stored value into the text a filter token shows.
        text: CustomTextFn,
    },
    /// A group of filters.
    Nested,
}

impl OperatorValue {
    /// A free-text `string` value.
    pub fn string() -> Self {
        OperatorValue::String {
            search_source: None,
            arbitrary_allowed: false,
        }
    }

    /// A `string_list` value of free text.
    pub fn string_list() -> Self {
        OperatorValue::StringList {
            search_source: None,
            arbitrary_allowed: false,
            tokenization: None,
        }
    }

    /// A `float` value.
    pub fn float() -> Self {
        OperatorValue::Float {
            min: None,
            max: None,
            units: None,
        }
    }

    /// An `integer` value.
    pub fn integer() -> Self {
        OperatorValue::Integer {
            min: None,
            max: None,
            units: None,
        }
    }

    /// The upstream `type` name.
    pub fn kind(&self) -> &'static str {
        match self {
            OperatorValue::Empty => "empty",
            OperatorValue::String { .. } => "string",
            OperatorValue::StringList { .. } => "string_list",
            OperatorValue::Integer { .. } => "integer",
            OperatorValue::Float { .. } => "float",
            OperatorValue::Time { .. } => "time",
            OperatorValue::DateAbsolute { .. } => "date_absolute",
            OperatorValue::DateRelative { .. } => "date_relative",
            OperatorValue::DateRange { .. } => "date_range",
            OperatorValue::Enum { .. } => "enum",
            OperatorValue::EnumList { .. } => "enum_list",
            OperatorValue::EntityList { .. } => "entity_list",
            OperatorValue::Custom { .. } => "custom",
            OperatorValue::Nested => "nested",
        }
    }

    /// Its search source, when its editor searches one.
    pub fn search_source(&self) -> Option<&ValueSource> {
        match self {
            OperatorValue::String { search_source, .. }
            | OperatorValue::StringList { search_source, .. }
            | OperatorValue::EntityList { search_source, .. } => search_source.as_ref(),
            _ => None,
        }
    }

    /// The enum choices, for `enum` and `enum_list`.
    pub fn enum_values(&self) -> Option<&[EnumItem]> {
        match self {
            OperatorValue::Enum { values } | OperatorValue::EnumList { values } => Some(values),
            _ => None,
        }
    }
}

impl fmt::Debug for OperatorValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind())
    }
}

/// An entity in an `entity_list` value (upstream `PowerSearchEntity`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerSearchEntity {
    /// The entity's id, which the filter stores.
    pub id: SharedString,
    /// Its name, shown in tokens and suggestions.
    pub label: SharedString,
    /// The URL of its photo, shown as an avatar.
    pub photo: Option<SharedString>,
}

/// A filter's value (upstream `FilterValue`).
#[derive(Clone, Debug, PartialEq)]
pub enum FilterValue {
    /// No value, for operators such as `is empty`.
    Empty,
    /// A string.
    String(SharedString),
    /// A list of strings.
    StringList(Vec<SharedString>),
    /// A whole number.
    Integer(i64),
    /// A decimal number.
    Float(f64),
    /// A time of day, `HH:MM`.
    Time(SharedString),
    /// A date, or an instant with a time of day.
    DateAbsolute {
        /// The instant, in Unix seconds.
        unix_seconds: i64,
    },
    /// A date relative to now, such as `3d_ago`.
    DateRelative(SharedString),
    /// A range between two dates.
    DateRange(DateTimeRange),
    /// One choice's value.
    Enum(SharedString),
    /// Several choices' values.
    EnumList(Vec<SharedString>),
    /// A list of entities.
    EntityList(Vec<PowerSearchEntity>),
    /// An app-defined value, as text.
    Custom(SharedString),
    /// A group of filters.
    Nested(Vec<PowerSearchFilter>),
}

impl FilterValue {
    /// The upstream `type` name.
    pub fn kind(&self) -> &'static str {
        match self {
            FilterValue::Empty => "empty",
            FilterValue::String(_) => "string",
            FilterValue::StringList(_) => "string_list",
            FilterValue::Integer(_) => "integer",
            FilterValue::Float(_) => "float",
            FilterValue::Time(_) => "time",
            FilterValue::DateAbsolute { .. } => "date_absolute",
            FilterValue::DateRelative(_) => "date_relative",
            FilterValue::DateRange(_) => "date_range",
            FilterValue::Enum(_) => "enum",
            FilterValue::EnumList(_) => "enum_list",
            FilterValue::EntityList(_) => "entity_list",
            FilterValue::Custom(_) => "custom",
            FilterValue::Nested(_) => "nested",
        }
    }
}

/// An operator's name: its own text, or a catalog key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OperatorLabel {
    /// Upstream `label`.
    Text(SharedString),
    /// Upstream `i18nKey`.
    Key(SharedString),
}

/// One way to compare a field (upstream `PowerSearchOperator`).
#[derive(Clone, Debug)]
pub struct PowerSearchOperator {
    /// The operator's key, which filters store.
    pub key: SharedString,
    /// Its visible name: its own text, or a catalog key.
    pub label: OperatorLabel,
    /// What its value is and how it is edited.
    pub value: OperatorValue,
    /// Upstream `isValueOnlyMatchAllowed`: a query of only a value offers
    /// this operator's rows (FR27).
    pub value_only_match: bool,
}

impl PowerSearchOperator {
    /// An operator named by its own `label`.
    pub fn new(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        value: OperatorValue,
    ) -> Self {
        PowerSearchOperator {
            key: key.into(),
            label: OperatorLabel::Text(label.into()),
            value,
            value_only_match: false,
        }
    }

    /// An operator named by a catalog key (upstream `i18nKey`).
    pub fn keyed(
        key: impl Into<SharedString>,
        i18n_key: impl Into<SharedString>,
        value: OperatorValue,
    ) -> Self {
        PowerSearchOperator {
            key: key.into(),
            label: OperatorLabel::Key(i18n_key.into()),
            value,
            value_only_match: false,
        }
    }

    /// Upstream `isValueOnlyMatchAllowed` (FR27).
    #[must_use]
    pub fn value_only_match(mut self, allowed: bool) -> Self {
        self.value_only_match = allowed;
        self
    }

    /// Upstream `resolveOperatorLabel`.
    pub fn label_text(&self, cx: &App) -> SharedString {
        match &self.label {
            OperatorLabel::Text(text) => text.clone(),
            OperatorLabel::Key(key) => rustryx_i18n::current(cx).t(key),
        }
    }
}

/// A field a filter can test (upstream `PowerSearchField`).
#[derive(Clone, Debug)]
pub struct PowerSearchField {
    /// The field's key, which filters store.
    pub key: SharedString,
    /// Its visible name.
    pub label: SharedString,
    /// The ways it can be compared.
    pub operators: Vec<PowerSearchOperator>,
    /// Upstream `icon`: shown next to the field's name.
    pub icon: Option<IconSource>,
    /// Upstream `defaultOperator`: the operator chosen when the field is picked; else the
    /// first.
    pub default_operator: Option<SharedString>,
    /// Upstream `group`: the label of the group the field is listed under.
    pub group: Option<SharedString>,
    /// Upstream `description`: text shown with the field in the suggestions.
    pub description: Option<SharedString>,
    /// Upstream `typeaheadAliases`: other words that find the field in the suggestions.
    pub typeahead_aliases: Vec<SharedString>,
    /// Upstream `typeaheadMinQueryLength`: how many characters a query needs before the field
    /// is suggested.
    pub typeahead_min_query_length: Option<usize>,
    /// Upstream `isValueMatchAllowed`: `Some(false)` turns off every
    /// value suggestion of the field.
    pub value_match_allowed: Option<bool>,
}

impl PowerSearchField {
    /// A field with this key and name, no operators yet.
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        PowerSearchField {
            key: key.into(),
            label: label.into(),
            operators: Vec::new(),
            icon: None,
            default_operator: None,
            group: None,
            description: None,
            typeahead_aliases: Vec::new(),
            typeahead_min_query_length: None,
            value_match_allowed: None,
        }
    }

    /// Adds an operator.
    #[must_use]
    pub fn operator(mut self, operator: PowerSearchOperator) -> Self {
        self.operators.push(operator);
        self
    }

    /// Upstream `operators`.
    #[must_use]
    pub fn operators(mut self, operators: impl IntoIterator<Item = PowerSearchOperator>) -> Self {
        self.operators.extend(operators);
        self
    }

    /// Upstream `defaultOperator`.
    #[must_use]
    pub fn default_operator(mut self, key: impl Into<SharedString>) -> Self {
        self.default_operator = Some(key.into());
        self
    }

    /// Upstream `icon`.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Upstream `group`.
    #[must_use]
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Upstream `description`.
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Upstream `typeaheadAliases`.
    #[must_use]
    pub fn aliases(mut self, aliases: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.typeahead_aliases = aliases.into_iter().map(Into::into).collect();
        self
    }

    /// Upstream `typeaheadMinQueryLength`.
    #[must_use]
    pub fn min_query_length(mut self, length: usize) -> Self {
        self.typeahead_min_query_length = Some(length);
        self
    }

    /// Upstream `isValueMatchAllowed`.
    #[must_use]
    pub fn value_match_allowed(mut self, allowed: bool) -> Self {
        self.value_match_allowed = Some(allowed);
        self
    }

    /// The operator with `key`.
    pub fn find_operator(&self, key: &str) -> Option<&PowerSearchOperator> {
        self.operators.iter().find(|o| o.key.as_ref() == key)
    }

    /// Upstream `getDefaultOperator`: the named default, else the first.
    pub fn default_op(&self) -> Option<&PowerSearchOperator> {
        match &self.default_operator {
            Some(key) => self.find_operator(key),
            None => self.operators.first(),
        }
    }
}

/// What a search can filter on (upstream `PowerSearchConfig`).
#[derive(Clone, Debug, Default)]
pub struct PowerSearchConfig {
    /// Upstream `name`: the configuration's name.
    pub name: SharedString,
    /// The fields a filter can test.
    pub fields: Vec<PowerSearchField>,
    /// Upstream `contentSearchFieldKey`: the field free text searches.
    pub content_search_field_key: Option<SharedString>,
}

impl PowerSearchConfig {
    /// A configuration with this name and no fields yet.
    pub fn new(name: impl Into<SharedString>) -> Self {
        PowerSearchConfig {
            name: name.into(),
            fields: Vec::new(),
            content_search_field_key: None,
        }
    }

    /// Adds a field.
    #[must_use]
    pub fn field(mut self, field: PowerSearchField) -> Self {
        self.fields.push(field);
        self
    }

    /// Upstream `contentSearchFieldKey`.
    #[must_use]
    pub fn content_search_field(mut self, key: impl Into<SharedString>) -> Self {
        self.content_search_field_key = Some(key.into());
        self
    }

    /// Upstream `getField`.
    pub fn find_field(&self, key: &str) -> Option<&PowerSearchField> {
        self.fields.iter().find(|f| f.key.as_ref() == key)
    }

    /// Upstream `getOperator`.
    pub fn find_operator(&self, field: &str, operator: &str) -> Option<&PowerSearchOperator> {
        self.find_field(field)
            .and_then(|f| f.find_operator(operator))
    }
}

/// One active filter (upstream `PowerSearchFilter`).
#[derive(Clone, Debug, PartialEq)]
pub struct PowerSearchFilter {
    /// The key of the field it tests.
    pub field: SharedString,
    /// The key of the operator it uses.
    pub operator: SharedString,
    /// The value it compares with.
    pub value: FilterValue,
    /// Upstream `isReadOnly`: shown, never edited or removed.
    pub read_only: bool,
}

impl PowerSearchFilter {
    /// A filter on `field` with `operator` and `value`, editable.
    pub fn new(
        field: impl Into<SharedString>,
        operator: impl Into<SharedString>,
        value: FilterValue,
    ) -> Self {
        PowerSearchFilter {
            field: field.into(),
            operator: operator.into(),
            value,
            read_only: false,
        }
    }

    /// Upstream `isReadOnly`.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

/// A filter being built (upstream `PartialFilter`).
#[derive(Clone, Debug, PartialEq)]
pub struct PartialFilter {
    /// The key of the field chosen so far.
    pub field: SharedString,
    /// The operator, once chosen.
    pub operator: Option<SharedString>,
    /// The value, once entered.
    pub value: Option<FilterValue>,
    /// Upstream `isReadOnly`: shown, never edited or removed.
    pub read_only: bool,
}

/// What a change did (upstream `PowerSearchChangeType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerSearchChangeType {
    /// A filter was added.
    Add,
    /// A filter was edited.
    Edit,
    /// A filter was removed.
    Remove,
}
