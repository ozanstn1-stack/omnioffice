//! Impress presentation model types extracted from `model.rs`.

use crate::model::{DocMetadata, ImageData};
use crate::model_calc::ChartData;
use crate::model_writer::{Run, TableData};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Impress
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlideSize {
    pub preset: String,
    pub width_pt: f64,
    pub height_pt: f64,
}

impl Default for SlideSize {
    fn default() -> Self {
        // 16:9 widescreen in points (13.333in x 7.5in).
        Self { preset: "16:9".into(), width_pt: 960.0, height_pt: 540.0 }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TextParagraph {
    pub text: String,
    pub level: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub size_pt: Option<f64>,
    pub color: Option<String>,
    pub align: String,
    pub bullet: bool,
    pub runs: Vec<Run>,
    /// Language tag for the paragraph text when it has no runs of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TextFrame {
    pub paragraphs: Vec<TextParagraph>,
    pub valign: String,
    pub font: Option<String>,
    pub size_pt: Option<f64>,
    pub color: Option<String>,
    pub align: String,
}

impl TextFrame {
    pub fn plain(&self) -> String {
        self.paragraphs.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShapeStyle {
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub stroke_width_pt: f64,
    pub opacity: f64,
    pub corner_radius_pt: f64,
    pub shadow: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LineSpec {
    pub x2: f64,
    pub y2: f64,
    pub begin_arrow: bool,
    pub end_arrow: bool,
    pub dash: String,
    /// Object the start point is glued to; the connector follows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub begin_object: Option<String>,
    /// Object the end point is glued to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_object: Option<String>,
    /// Connection site index (0 = top, 1 = left, 2 = bottom, 3 = right) on
    /// the begin object; used by the OOXML `stCxn` attribute.
    #[serde(default)]
    pub begin_site: u32,
    #[serde(default)]
    pub end_site: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlideObject {
    pub id: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rotation: f64,
    pub z: i32,
    pub text: Option<TextFrame>,
    pub image: Option<ImageData>,
    pub style: Option<ShapeStyle>,
    pub line: Option<LineSpec>,
    pub table: Option<TableData>,
    pub chart: Option<ChartData>,
    /// Flat group membership kept for files written before V3; new groups use
    /// the `group` kind with `children`.
    pub group_id: Option<String>,
    /// Children of a `group` object. Coordinates are absolute; moving or
    /// resizing the group transforms every child.
    #[serde(default)]
    pub children: Vec<SlideObject>,
    /// Placeholder role on a master or layout: `title`, `body`, `subtitle`,
    /// `footer`, `slideNumber`, `date`.
    #[serde(default)]
    pub placeholder: Option<String>,
    pub name: String,
}

impl Default for SlideObject {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: "rect".into(),
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 100.0,
            rotation: 0.0,
            z: 0,
            text: None,
            image: None,
            style: None,
            line: None,
            table: None,
            chart: None,
            group_id: None,
            children: Vec::new(),
            placeholder: None,
            name: String::new(),
        }
    }
}

impl SlideObject {
    pub fn new(kind: &str, x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), kind: kind.to_string(), x, y, w, h, z: 1, ..Default::default() }
    }
}

/// One animation applied to a slide object during the slideshow.
///
/// `kind` is `entrance`, `emphasis` or `exit`; `trigger` is `onClick`,
/// `withPrevious` or `afterPrevious`. The model is deliberately small: it is
/// the subset the built-in slideshow can actually execute.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Animation {
    pub id: String,
    pub object_id: String,
    pub kind: String,
    pub effect: String,
    pub trigger: String,
    pub duration_ms: u32,
    pub delay_ms: u32,
    pub order: u32,
}

/// A layout inside a master. Placeholder objects on the layout are inherited
/// by slides that use it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlideLayout {
    pub id: String,
    pub name: String,
    /// `title`, `titleContent`, `twoContent`, `section`, `blank`, ...
    pub kind: String,
    pub objects: Vec<SlideObject>,
}

/// A slide master: theme, background and the layouts slides inherit from.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlideMaster {
    pub id: String,
    pub name: String,
    pub theme: String,
    pub background: Option<String>,
    pub objects: Vec<SlideObject>,
    pub layouts: Vec<SlideLayout>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Slide {
    pub id: String,
    /// Legacy editor layout preset; kept so old files keep their meaning.
    pub layout: String,
    /// Master this slide inherits from; `None` means the deck default.
    #[serde(default)]
    pub master_id: Option<String>,
    /// Layout inside the master; `None` means no inherited layout.
    #[serde(default)]
    pub layout_id: Option<String>,
    pub background: Option<String>,
    pub transition: Option<String>,
    pub transition_ms: u32,
    pub objects: Vec<SlideObject>,
    #[serde(default)]
    pub animations: Vec<Animation>,
    pub notes: String,
    /// Hidden slides stay in the file but are skipped by the slideshow and
    /// the PDF export.
    #[serde(default)]
    pub hidden: bool,
}

impl Default for Slide {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            layout: "titleContent".into(),
            master_id: None,
            layout_id: None,
            background: None,
            transition: None,
            transition_ms: 500,
            objects: Vec::new(),
            animations: Vec::new(),
            notes: String::new(),
            hidden: false,
        }
    }
}

/// Deck-wide footer, date and slide-number settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlideFooter {
    /// Master switch for everything below.
    pub enabled: bool,
    pub text: String,
    pub show_text: bool,
    pub show_slide_number: bool,
    pub show_date: bool,
    /// Literal date text, so exports stay deterministic.
    pub date_text: String,
}

/// Optional user-edited theme palette override for a deck.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomSlideTheme {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Deck {
    pub id: String,
    pub title: String,
    pub size: SlideSize,
    pub theme: String,
    pub slides: Vec<Slide>,
    /// Slide masters with their layouts. Empty means the deck uses the
    /// built-in editor theme and no inheritance.
    #[serde(default)]
    pub masters: Vec<SlideMaster>,
    pub metadata: DocMetadata,
    /// Default text language of the deck (BCP 47), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Footer/date/slide-number settings; `None` means all off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<SlideFooter>,
    /// Optional custom theme palette override edited by ThemePaletteDialog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_theme: Option<CustomSlideTheme>,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: "Untitled presentation".into(),
            size: SlideSize::default(),
            theme: "minimal".into(),
            slides: vec![Slide::default()],
            masters: Vec::new(),
            metadata: DocMetadata::default(),
            lang: None,
            footer: None,
            custom_theme: None,
        }
    }
}

impl Deck {
    pub fn new_blank(title: &str) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), title: title.to_string(), ..Default::default() }
    }

    pub fn master(&self, id: &str) -> Option<&SlideMaster> {
        self.masters.iter().find(|master| master.id == id)
    }

    /// The master a slide inherits from: its own, or the first deck master.
    pub fn master_for(&self, slide: &Slide) -> Option<&SlideMaster> {
        slide.master_id.as_deref().and_then(|id| self.master(id)).or_else(|| self.masters.first())
    }

    pub fn layout_for(&self, slide: &Slide) -> Option<&SlideLayout> {
        let master = self.master_for(slide)?;
        let layout_id = slide.layout_id.as_deref()?;
        master.layouts.iter().find(|layout| layout.id == layout_id)
    }

    /// The objects a slide shows, including inherited master and layout
    /// objects. Object ids from the slide are kept; inherited objects are
    /// returned with a `master:`/`layout:` id prefix so the editor can tell
    /// them apart and render them as non-editable background content.
    pub fn inherited_objects(&self, slide: &Slide) -> Vec<SlideObject> {
        let mut out = Vec::new();
        if let Some(master) = self.master_for(slide) {
            for object in &master.objects {
                let mut inherited = object.clone();
                inherited.id = format!("master:{}", object.id);
                out.push(inherited);
            }
            if let Some(layout) = self.layout_for(slide) {
                for object in &layout.objects {
                    let mut inherited = object.clone();
                    inherited.id = format!("layout:{}", object.id);
                    out.push(inherited);
                }
            }
        }
        out
    }
}
