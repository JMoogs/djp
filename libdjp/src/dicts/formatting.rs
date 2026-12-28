use super::{
    ComplexContent, ComplexContentType, Frequency, Meaning, TermDefinition, TermMeaning,
    yomitan::Style,
};
use std::collections::BTreeMap;

pub trait ToHtml {
    fn to_html(&self) -> String;
}

impl<T> ToHtml for Vec<T>
where
    T: ToHtml,
{
    fn to_html(&self) -> String {
        if self.is_empty() {
            return String::new();
        }

        let mut html = String::from("<ul>");
        for item in self {
            html.push_str("<li>");
            html.push_str(&item.to_html());
            html.push_str("</li>");
        }
        html.push_str("</ul>");
        html
    }
}

// Everything in a dictionary is untrusted: a dictionary is a zip file from the internet, and
// this HTML is put into the app's webview and onto Anki cards. So every piece of text and every
// attribute value is escaped, attribute names and CSS values are checked, and links and images
// may only use the URL schemes listed in `safe_url`. The only markup that comes out of here is
// the fixed set of tags below.

/// Escape text so that it is shown as it is written wherever it lands in HTML, between tags
/// or inside a double-quoted attribute.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

/// Escaped text with its line breaks kept
fn text_to_html(text: &str) -> String {
    escape(text).replace('\n', "<br>")
}

/// The URL, if it is safe to put in an `href` or `src`.
///
/// Allowed are `http:` and `https:` URLs, and URLs without a scheme: a path to an asset, or
/// the `?query=...` links dictionaries use to refer to other entries. Everything else is
/// refused, which covers `javascript:`, `data:`, `vbscript:` and `file:`.
///
/// Browsers ignore whitespace around a URL and tabs and line breaks anywhere in it
/// (`java\tscript:` runs), so those are removed before looking. Spaces inside are kept: the
/// path to an asset can have them.
fn safe_url(url: &str) -> Option<String> {
    let url: String = url.trim().chars().filter(|c| !c.is_control()).collect();
    // A scheme is what comes before the first colon, if nothing that ends a scheme comes first
    let scheme = url
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .filter(|scheme| !scheme.contains(['/', '?', '#']));
    match scheme {
        None => Some(url),
        Some(scheme) if scheme.eq_ignore_ascii_case("http") => Some(url),
        Some(scheme) if scheme.eq_ignore_ascii_case("https") => Some(url),
        // A Windows path to an asset, `C:\...`
        Some(scheme) if scheme.len() == 1 && scheme.chars().all(|c| c.is_ascii_alphabetic()) => {
            Some(url)
        }
        Some(_) => None,
    }
}

/// ` name="value"` with the value escaped, ready to follow a tag name or another attribute
fn attribute(name: &str, value: &str) -> String {
    format!(" {name}=\"{}\"", escape(value))
}

impl ToHtml for String {
    fn to_html(&self) -> String {
        text_to_html(self)
    }
}

impl ToHtml for Meaning {
    fn to_html(&self) -> String {
        self.meaning.to_html()
    }
}

impl ToHtml for Frequency {
    fn to_html(&self) -> String {
        self.frequency.to_string().to_html()
    }
}

impl ToHtml for TermMeaning {
    fn to_html(&self) -> String {
        format!(
            "<div class=\"term-meaning\">{}</div>",
            self.definition.to_html()
        )
    }
}

impl ToHtml for TermDefinition {
    fn to_html(&self) -> String {
        match self {
            TermDefinition::Simple(s) => s.to_html(),
            TermDefinition::Image(dict_image) => {
                image_to_html(&dict_image.path, "dictionary image")
            }
            TermDefinition::Deinflection {
                deinflection_rules,
                uninflected,
            } => {
                let rules_html = deinflection_rules
                    .iter()
                    .map(|r| format!("<li>{}</li>", escape(r)))
                    .collect::<String>();
                format!(
                    "<div class=\"deinflection\">Uninflected form: {}<ul>{}</ul></div>",
                    escape(uninflected),
                    rules_html
                )
            }
            TermDefinition::Complex(complex_content) => complex_content.to_html(),
        }
    }
}

/// An `<img>`, or nothing if its path is not a safe URL
fn image_to_html(path: &str, alt: &str) -> String {
    match safe_url(path) {
        Some(src) => format!("<img{}{}>", attribute("src", &src), attribute("alt", alt)),
        None => String::new(),
    }
}

impl ToHtml for ComplexContent {
    fn to_html(&self) -> String {
        let children = self.render_children_and_content();

        // The tag name and the attributes that belong to this kind of element
        let (tag, mut attrs) = match &self.type_data {
            ComplexContentType::String(s) => return text_to_html(s) + &children,
            ComplexContentType::Unknown => return children,
            ComplexContentType::Image { image } => return image_to_html(&image.path, "image"),
            ComplexContentType::Link(href) => match safe_url(href) {
                Some(href) => (
                    "a",
                    attribute("href", &href)
                        + &attribute("target", "_blank")
                        + &attribute("rel", "noopener noreferrer"),
                ),
                // The text of a link that goes nowhere safe is still shown
                None => ("a", String::new()),
            },
            ComplexContentType::Spacing => ("br", String::new()),
            ComplexContentType::OrderedList => ("ol", String::new()),
            ComplexContentType::UnorderedList => ("ul", String::new()),
            ComplexContentType::ListItem => ("li", String::new()),
            ComplexContentType::Details => ("details", String::new()),
            ComplexContentType::Summary => ("summary", String::new()),
            ComplexContentType::Span => ("span", String::new()),
            ComplexContentType::Div => ("div", String::new()),
            ComplexContentType::Ruby => ("ruby", String::new()),
            ComplexContentType::Rt => ("rt", String::new()),
            ComplexContentType::Rp => ("rp", String::new()),
            ComplexContentType::Table => ("table", String::new()),
            ComplexContentType::Thead => ("thead", String::new()),
            ComplexContentType::Tbody => ("tbody", String::new()),
            ComplexContentType::Tfoot => ("tfoot", String::new()),
            ComplexContentType::Tr => ("tr", String::new()),
            ComplexContentType::Td { col_span, row_span } => {
                ("td", span_attributes(col_span, row_span))
            }
            ComplexContentType::Th { col_span, row_span } => {
                ("th", span_attributes(col_span, row_span))
            }
        };

        if let Some(data) = &self.data {
            attrs.push_str(&data_to_html_data(data));
        }
        if let Some(lang) = &self.lang {
            attrs.push_str(&attribute("lang", lang));
        }
        if let Some(style) = &self.style {
            attrs.push_str(&attribute("style", &style_to_html_style(style)));
        }
        if let Some(title) = &self.title {
            attrs.push_str(&attribute("title", title));
        }

        // <br> has no content and no closing tag
        if tag == "br" {
            return format!("<br{attrs}>");
        }
        format!("<{tag}{attrs}>{children}</{tag}>")
    }
}

impl ComplexContent {
    /// Helper to render the content and children fields.
    fn render_children_and_content(&self) -> String {
        let mut html = String::new();
        if let Some(content) = &self.content {
            html.push_str(&content.to_html());
        }
        if let Some(children) = &self.children {
            for child in children.iter() {
                html.push_str(&child.to_html());
            }
        }
        html
    }
}

// --- Helper Functions ---

fn span_attributes(col_span: &Option<u32>, row_span: &Option<u32>) -> String {
    let mut attrs = String::new();
    if let Some(cs) = col_span {
        attrs.push_str(&attribute("colspan", &cs.to_string()));
    }
    if let Some(rs) = row_span {
        attrs.push_str(&attribute("rowspan", &rs.to_string()));
    }
    attrs
}

/// `data-*` attributes. The name of an attribute cannot be escaped, so one that is not made of
/// letters, digits, `-` and `_` is left out.
fn data_to_html_data(data: &BTreeMap<String, String>) -> String {
    data.iter()
        .filter(|(key, _)| {
            !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .map(|(key, value)| attribute(&format!("data-{key}"), value))
        .collect()
}

/// Whether a CSS value can only set the property it is given for.
///
/// `;` would start another declaration, braces and `@` other rules, a backslash is a CSS
/// escape that can spell any of these, and `url(` makes the page fetch something (which tells
/// a remote server that the entry was looked up).
fn is_safe_css_value(value: &str) -> bool {
    let lowercase = value.to_ascii_lowercase();
    !value.contains([';', '{', '}', '\\', '<', '>', '@'])
        && !["url(", "expression(", "javascript:"]
            .iter()
            .any(|unsafe_part| lowercase.contains(unsafe_part))
}

fn style_to_html_style(style: &Style) -> String {
    let mut styles = Vec::new();
    // A declaration whose value could do more than set its property is left out
    let mut push = |property: &str, value: &str| {
        if is_safe_css_value(value) {
            styles.push(format!("{property}: {value}"));
        }
    };

    push("font-style", &style.font_style);
    push("font-weight", &style.font_weight);
    push("font-size", &style.font_size);

    if let Some(color) = &style.color {
        push("color", color);
    }
    if let Some(background) = &style.background {
        push("background", background);
    }
    if let Some(background_color) = &style.background_color {
        push("background-color", background_color);
    }

    push(
        "text-decoration-line",
        &style.text_decoration_line.get_space_separated(),
    );
    push("text-decoration-style", &style.text_decoration_style);
    if let Some(text_decoration_color) = &style.text_decoration_color {
        push("text-decoration-color", text_decoration_color);
    }

    if let Some(border_color) = &style.border_color {
        push("border-color", border_color);
    }
    if let Some(border_style) = &style.border_style {
        push("border-style", border_style);
    }
    if let Some(border_width) = &style.border_width {
        push("border-width", border_width);
    }
    if let Some(border_radius) = &style.border_radius {
        push("border-radius", border_radius);
    }
    if let Some(clip_path) = &style.clip_path {
        push("clip-path", clip_path);
    }

    push("vertical-align", &style.vertical_align);
    push("text-align", &style.text_align);

    if let Some(text_emphasis) = &style.text_emphasis {
        push("text-emphasis", text_emphasis);
    }
    if let Some(text_shadow) = &style.text_shadow {
        push("text-shadow", text_shadow);
    }
    if let Some(margin) = &style.margin {
        push("margin", margin);
    }
    if let Some(margin_top) = &style.margin_top {
        push("margin-top", &margin_top.get_value());
    }
    if let Some(margin_right) = &style.margin_right {
        push("margin-right", &margin_right.get_value());
    }
    if let Some(margin_bottom) = &style.margin_bottom {
        push("margin-bottom", &margin_bottom.get_value());
    }
    if let Some(margin_left) = &style.margin_left {
        push("margin-left", &margin_left.get_value());
    }

    if let Some(padding) = &style.padding {
        push("padding", padding);
    }
    if let Some(padding_top) = &style.padding_top {
        push("padding-top", padding_top);
    }
    if let Some(padding_right) = &style.padding_right {
        push("padding-right", padding_right);
    }
    if let Some(padding_bottom) = &style.padding_bottom {
        push("padding-bottom", padding_bottom);
    }
    if let Some(padding_left) = &style.padding_left {
        push("padding-left", padding_left);
    }

    push("word-break", &style.word_break);
    push("white-space", &style.white_space);
    push("cursor", &style.cursor);
    push("list-style-type", &style.list_style_type);

    styles.join("; ")
}

#[cfg(test)]
mod tests {
    use super::super::yomitan::YTTermDefinition;
    use super::*;
    use serde_json::json;

    /// The HTML of a definition as it would be written in a dictionary's term bank
    fn html(definition: serde_json::Value) -> String {
        let parsed: YTTermDefinition = serde_json::from_value(definition).unwrap();
        TermDefinition::from(parsed).to_html()
    }

    fn structured(content: serde_json::Value) -> String {
        html(json!({"type": "structured-content", "content": content}))
    }

    #[test]
    fn ordinary_content_renders_with_spaces_between_attributes() {
        assert_eq!(
            structured(json!({
                "tag": "span",
                "data": {"code": "v1", "content": "pos"},
                "lang": "ja",
                "title": "ichidan verb",
                "content": "食べる"
            })),
            "<span data-code=\"v1\" data-content=\"pos\" lang=\"ja\" title=\"ichidan verb\">食べる</span>"
        );
        assert_eq!(
            structured(json!({"tag": "td", "colSpan": 2, "rowSpan": 3, "content": "x"})),
            "<td colspan=\"2\" rowspan=\"3\">x</td>"
        );
        assert_eq!(
            structured(json!(["a", {"tag": "br"}, {"tag": "ruby", "content": [
                "犬", {"tag": "rt", "content": "いぬ"}
            ]}])),
            "a<br><ruby>犬<rt>いぬ</rt></ruby>"
        );
        assert_eq!(html(json!("one\ntwo")), "one<br>two");
        assert_eq!(
            structured(json!({"tag": "a", "href": "?query=犬&wildcards=off", "content": "犬"})),
            "<a href=\"?query=犬&amp;wildcards=off\" target=\"_blank\" rel=\"noopener noreferrer\">犬</a>"
        );
        assert_eq!(
            structured(json!({"tag": "img", "path": "img/a b.png"})),
            "<img src=\"img/a b.png\" alt=\"image\">"
        );
    }

    #[test]
    fn text_is_escaped() {
        let hostile = "\"><script>alert(1)</script><img src=x onerror=alert(1)>";
        let escaped =
            "&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;&lt;img src=x onerror=alert(1)&gt;";
        // A plain definition, and text inside structured content
        assert_eq!(html(json!(hostile)), escaped);
        assert_eq!(
            structured(json!({"tag": "div", "content": hostile})),
            format!("<div>{escaped}</div>")
        );
        assert_eq!(html(json!("a & b < c")), "a &amp; b &lt; c");
        // A deinflection definition: [uninflected, [rules]]
        assert_eq!(
            html(json!(["<b>食べる</b>", ["<i>past</i>"]])),
            "<div class=\"deinflection\">Uninflected form: &lt;b&gt;食べる&lt;/b&gt;<ul><li>&lt;i&gt;past&lt;/i&gt;</li></ul></div>"
        );
    }

    #[test]
    fn attribute_values_cannot_close_their_quotes() {
        let rendered = structured(json!({
            "tag": "span",
            "lang": "ja\" onmouseover=\"alert(1)",
            "title": "x\"><script>alert(1)</script>",
            "data": {"content": "a\" onclick=\"alert(1)"},
            "content": "text"
        }));
        assert_eq!(
            rendered,
            "<span data-content=\"a&quot; onclick=&quot;alert(1)\" \
             lang=\"ja&quot; onmouseover=&quot;alert(1)\" \
             title=\"x&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;\">text</span>"
        );
        // Every quote in the output opens or closes one of the three attributes
        assert_eq!(rendered.matches('"').count(), 6);
        assert!(!rendered.contains("<script"));
    }

    #[test]
    fn attribute_names_that_are_not_plain_are_dropped() {
        let rendered = structured(json!({
            "tag": "span",
            "data": {
                "ok-name_1": "kept",
                "x onclick=alert(1) y": "dropped",
                "a\"><script>": "dropped",
                "": "dropped"
            },
            "content": "text"
        }));
        assert_eq!(rendered, "<span data-ok-name_1=\"kept\">text</span>");
    }

    #[test]
    fn links_and_images_only_use_safe_schemes() {
        for unsafe_url in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            " javascript:alert(1)",
            "java\tscript:alert(1)",
            "java\nscript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "file:///etc/passwd",
        ] {
            assert_eq!(safe_url(unsafe_url), None, "{unsafe_url:?}");
            // The link keeps its text but goes nowhere
            assert_eq!(
                structured(json!({"tag": "a", "href": unsafe_url, "content": "click"})),
                "<a>click</a>"
            );
            // The image is left out
            assert_eq!(structured(json!({"tag": "img", "path": unsafe_url})), "");
            assert_eq!(html(json!({"type": "image", "path": unsafe_url})), "");
        }
        for safe in [
            "https://example.com/a?b=c",
            "http://example.com",
            "?query=犬",
            "img/a.png",
            "/Users/me/Application Support/assets/1/a.png",
            "C:\\assets\\a.png",
            "a/b:c.png",
        ] {
            assert_eq!(safe_url(safe).as_deref(), Some(safe), "{safe:?}");
        }
        // A quote in a URL cannot end the attribute
        assert_eq!(
            html(json!({"type": "image", "path": "a.png\" onerror=\"alert(1)"})),
            "<img src=\"a.png&quot; onerror=&quot;alert(1)\" alt=\"dictionary image\">"
        );
    }

    #[test]
    fn style_values_cannot_add_declarations_or_fetch_urls() {
        let rendered = structured(json!({
            "tag": "span",
            "style": {
                "color": "red",
                "fontWeight": "bold; position: fixed; top: 0",
                "background": "url(https://tracker.example/pixel.png)",
                "backgroundColor": "blue\" onmouseover=\"alert(1)",
                "textAlign": "exp\\72 ession(alert(1))",
                "marginTop": 2.5
            },
            "content": "text"
        }));
        let style = rendered
            .strip_prefix("<span style=\"")
            .and_then(|rest| rest.split_once("\">text</span>"))
            .expect("one style attribute and nothing else")
            .0;
        assert!(style.contains("color: red"));
        assert!(style.contains("margin-top: 2.5"));
        // The quote is escaped, so the value stays inside the style attribute
        assert!(style.contains("background-color: blue&quot; onmouseover=&quot;alert(1)"));
        assert!(!style.contains("position"));
        assert!(!style.contains("url("));
        assert!(!style.contains("font-weight"));
        assert!(!style.contains("text-align"));
        assert!(!style.contains('"'));
    }
}
