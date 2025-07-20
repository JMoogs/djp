use super::{
    ComplexContent, ComplexContentType, Frequency, Meaning, Reading, TermDefinition, TermMeaning,
    yomitan::Style,
};
//
// pub trait ToHtml {
//     fn to_html(&self) -> String;
// }
//
// impl<T> ToHtml for Vec<T>
// where
//     T: ToHtml,
// {
//     fn to_html(&self) -> String {
//         let mut html = String::new();
//         html.push_str("<ul>");
//         for item in self {
//             html.push_str("<li>");
//             html.push_str(&item.to_html());
//             html.push_str("</li>");
//         }
//         html.push_str("</ul>");
//
//         html
//     }
// }
//
// impl ToHtml for String {
//     fn to_html(&self) -> String {
//         self.clone()
//     }
// }
//
// impl ToHtml for Reading {
//     fn to_html(&self) -> String {
//         self.reading.to_html()
//     }
// }
//
// impl ToHtml for Meaning {
//     fn to_html(&self) -> String {
//         self.meaning.to_html()
//     }
// }
//
// impl ToHtml for Frequency {
//     fn to_html(&self) -> String {
//         self.frequency.to_string().to_html()
//     }
// }
//
// impl ToHtml for TermMeaning {
//     fn to_html(&self) -> String {
//         let mut html = String::new();
//         html.push_str("<div class=\"term-meaning\">");
//         html.push_str(self.definition.to_html().as_str());
//         html.push_str("</div>");
//         html
//     }
// }
//
// impl ToHtml for TermDefinition {
//     fn to_html(&self) -> String {
//         match &self {
//             TermDefinition::Simple(s) => s.to_html(),
//             TermDefinition::Image(_dict_image) => todo!(),
//             TermDefinition::Deinflection {
//                 deinflection_rules: _deinflection_rules,
//                 uninflected: _uninflected,
//             } => todo!(),
//             TermDefinition::Complex(complex_content) => complex_content.to_html(),
//         }
//     }
// }
//
// impl ToHtml for ComplexContent {
//     fn to_html(&self) -> String {
//         let mut html = String::new();
//
//         let (opening_tag, contents, closing_tag) = get_complex_content_type_tags(&self.type_data);
//
//         // Add attributes to the opening tag
//         if !opening_tag.is_empty() {
//             html.push_str(&opening_tag);
//
//             if let Some(data) = &self.data {
//                 html.push_str(&data_to_html_data(data));
//             }
//             if let Some(lang) = &self.lang {
//                 html.push_str(&format!("lang=\"{}\" ", lang));
//             }
//             if let Some(style) = &self.style {
//                 html.push_str(&format!("style=\"{}\" ", style_to_html_style(style)));
//             }
//             if let Some(title) = &self.title {
//                 html.push_str(&format!("title=\"{}\" ", title));
//             }
//
//             // Trim the trailing space
//             html = html.trim_end().to_string();
//
//             html.push_str(">");
//         }
//
//         // Add the contents if any
//         if !contents.is_empty() {
//             html.push_str(&contents);
//         }
//
//         // Add content field and children if they exist
//         if let Some(content) = &self.content {
//             html.push_str(&content.to_html());
//         }
//
//         if let Some(children) = &self.children {
//             for child in children.iter() {
//                 html.push_str(&child.to_html());
//             }
//         }
//
//         if !closing_tag.is_empty() {
//             html.push_str(&closing_tag);
//         }
//
//         html
//     }
// }
//
// fn data_to_html_data(data: &HashMap<String, String>) -> String {
//     let mut html = String::new();
//     for (key, value) in data {
//         html.push_str(&format!("data-{}=\"{}\" ", key, value));
//     }
//     html
// }
//
// fn style_to_html_style(style: &Style) -> String {
//     let mut styles = Vec::new();
//
//     styles.push(format!("font-style: {}", style.font_style));
//     styles.push(format!("font-weight: {}", style.font_weight));
//     styles.push(format!("font-size: {}", style.font_size));
//
//     if let Some(color) = &style.color {
//         styles.push(format!("color: {}", color));
//     }
//     if let Some(background) = &style.background {
//         styles.push(format!("background: {}", background));
//     }
//     if let Some(background_color) = &style.background_color {
//         styles.push(format!("background-color: {}", background_color));
//     }
//
//     styles.push(format!(
//         "text-decoration-line: {}",
//         style.text_decoration_line.get_space_separated()
//     ));
//     styles.push(format!(
//         "text-decoration-style: {}",
//         style.text_decoration_style
//     ));
//     if let Some(text_decoration_color) = &style.text_decoration_color {
//         styles.push(format!("text-decoration-color: {}", text_decoration_color));
//     }
//
//     if let Some(border_color) = &style.border_color {
//         styles.push(format!("border-color: {}", border_color));
//     }
//     if let Some(border_style) = &style.border_style {
//         styles.push(format!("border-style: {}", border_style));
//     }
//     if let Some(border_width) = &style.border_width {
//         styles.push(format!("border-width: {}", border_width));
//     }
//     if let Some(border_radius) = &style.border_radius {
//         styles.push(format!("border-radius: {}", border_radius));
//     }
//     if let Some(clip_path) = &style.clip_path {
//         styles.push(format!("clip-path: {}", clip_path));
//     }
//
//     styles.push(format!("vertical-align: {}", style.vertical_align));
//     styles.push(format!("text-align: {}", style.text_align));
//
//     if let Some(text_emphasis) = &style.text_emphasis {
//         styles.push(format!("text-emphasis: {}", text_emphasis));
//     }
//     if let Some(text_shadow) = &style.text_shadow {
//         styles.push(format!("text-shadow: {}", text_shadow));
//     }
//
//     if let Some(margin) = &style.margin {
//         styles.push(format!("margin: {}", margin));
//     }
//     if let Some(margin_top) = &style.margin_top {
//         styles.push(format!("margin-top: {}", margin_top.get_value()));
//     }
//     if let Some(margin_right) = &style.margin_right {
//         styles.push(format!("margin-right: {}", margin_right.get_value()));
//     }
//     if let Some(margin_bottom) = &style.margin_bottom {
//         styles.push(format!("margin-bottom: {}", margin_bottom.get_value()));
//     }
//     if let Some(margin_left) = &style.margin_left {
//         styles.push(format!("margin-left: {}", margin_left.get_value()));
//     }
//
//     if let Some(padding) = &style.padding {
//         styles.push(format!("padding: {}", padding));
//     }
//     if let Some(padding_top) = &style.padding_top {
//         styles.push(format!("padding-top: {}", padding_top));
//     }
//     if let Some(padding_right) = &style.padding_right {
//         styles.push(format!("padding-right: {}", padding_right));
//     }
//     if let Some(padding_bottom) = &style.padding_bottom {
//         styles.push(format!("padding-bottom: {}", padding_bottom));
//     }
//     if let Some(padding_left) = &style.padding_left {
//         styles.push(format!("padding-left: {}", padding_left));
//     }
//
//     styles.push(format!("word-break: {}", style.word_break));
//     styles.push(format!("white-space: {}", style.white_space));
//     styles.push(format!("cursor: {}", style.cursor));
//     styles.push(format!("list-style-type: {}", style.list_style_type));
//
//     styles.join("; ")
// }
//
// /// Returns an unclosed opening tag, followed by data that should be put after the opening tag is
// /// closed, followed by a closing tag.
// fn get_complex_content_type_tags(content_type: &ComplexContentType) -> (String, String, String) {
//     match content_type {
//         ComplexContentType::String(s) => (format!("<p "), s.clone(), "</p>".to_string()),
//         ComplexContentType::Link(href) => (
//             format!("<a href=\"{}\" ", href),
//             String::new(),
//             "</a>".to_string(),
//         ),
//         ComplexContentType::Image { image: _image } => todo!(),
//         ComplexContentType::Spacing => ("<br ".to_string(), String::new(), String::new()),
//         ComplexContentType::OrderedList => ("<ol ".to_string(), String::new(), "</ol>".to_string()),
//         ComplexContentType::UnorderedList => {
//             ("<ul ".to_string(), String::new(), "</ul>".to_string())
//         }
//         ComplexContentType::ListItem => ("<li ".to_string(), String::new(), "</li>".to_string()),
//         ComplexContentType::Details => todo!(),
//         ComplexContentType::Summary => todo!(),
//         ComplexContentType::Span => todo!(),
//         ComplexContentType::Div => todo!(),
//         ComplexContentType::Ruby => ("<ruby ".to_string(), String::new(), "</ruby>".to_string()),
//         ComplexContentType::Rt => todo!(),
//         ComplexContentType::Rp => todo!(),
//         ComplexContentType::Table => ("<table ".to_string(), String::new(), "</table>".to_string()),
//         ComplexContentType::Thead => ("<thead ".to_string(), String::new(), "</thead>".to_string()),
//         ComplexContentType::Tbody => ("<tbody ".to_string(), String::new(), "</tbody>".to_string()),
//         ComplexContentType::Tfoot => ("<tfoot ".to_string(), String::new(), "</tfoot>".to_string()),
//         ComplexContentType::Tr => ("<tr ".to_string(), String::new(), "</tr>".to_string()),
//         ComplexContentType::Td { col_span, row_span } => {
//             let mut opening = String::from("<td");
//             if let Some(col_span) = col_span {
//                 opening.push_str(&format!(" colspan=\"{}\"", col_span));
//             }
//             if let Some(row_span) = row_span {
//                 opening.push_str(&format!(" rowspan=\"{}\"", row_span));
//             }
//             opening.push_str(" ");
//             (opening, String::new(), "</td>".to_string())
//         }
//         ComplexContentType::Th { col_span, row_span } => {
//             let mut opening = String::from("<th");
//             if let Some(col_span) = col_span {
//                 opening.push_str(&format!(" colspan=\"{}\"", col_span));
//             }
//             if let Some(row_span) = row_span {
//                 opening.push_str(&format!(" rowspan=\"{}\"", row_span));
//             }
//             opening.push_str(" ");
//             (opening, String::new(), "</th>".to_string())
//         }
//         ComplexContentType::Unknown => (String::new(), String::new(), String::new()),
//     }
// }
//
//
use std::collections::HashMap; // Assuming these are needed for the other structs

// NOTE: The definitions for the following structs are assumed to exist in `super`.
// ComplexContent, ComplexContentType, Frequency, Meaning, Reading,
// TermDefinition, TermMeaning, yomitan::Style, DecorationLine, NumberOrString

// --- ToHtml Trait Definition ---

pub trait ToHtml {
    fn to_html(&self) -> String;
}

// --- Generic Implementations ---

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

impl ToHtml for String {
    fn to_html(&self) -> String {
        self.clone()
    }
}

// --- Specific Type Implementations ---

impl ToHtml for Reading {
    fn to_html(&self) -> String {
        self.reading.to_html()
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
                format!(
                    "<img src=\"{}\" alt=\"dictionary image\"/>",
                    dict_image.path
                )
            }
            TermDefinition::Deinflection {
                deinflection_rules,
                uninflected,
            } => {
                let rules_html = deinflection_rules
                    .iter()
                    .map(|r| format!("<li>{}</li>", r))
                    .collect::<String>();
                format!(
                    "<div class=\"deinflection\">Uninflected form: {}<ul>{}</ul></div>",
                    uninflected, rules_html
                )
            }
            TermDefinition::Complex(complex_content) => complex_content.to_html(),
        }
    }
}

impl ToHtml for ComplexContent {
    fn to_html(&self) -> String {
        let (mut tag, inner_content, closing_tag) = get_complex_content_type_tags(&self.type_data);

        // If the tag is empty, it means we don't wrap the content in anything.
        if tag.is_empty() {
            return format!("{}{}", inner_content, self.render_children_and_content());
        }

        let mut attrs = String::new();

        if let Some(data) = &self.data {
            attrs.push_str(&data_to_html_data(data));
        }
        if let Some(lang) = &self.lang {
            attrs.push_str(&format!("lang=\"{}\" ", lang));
        }
        if let Some(style) = &self.style {
            attrs.push_str(&format!("style=\"{}\" ", style_to_html_style(style)));
        }
        if let Some(title) = &self.title {
            attrs.push_str(&format!("title=\"{}\" ", title));
        }

        // Add attributes to the tag.
        // This logic handles tags that might already have attributes (like `a href...`).
        if !attrs.is_empty() {
            tag.push(' ');
            tag.push_str(attrs.trim_end());
        }

        let rendered_content = format!("{}{}", inner_content, self.render_children_and_content());

        // Handle self-closing tags like <br> or <img>
        if closing_tag.is_empty() {
            return format!("<{}>", tag);
        }

        format!("<{}>{}</{}>", tag, rendered_content, closing_tag)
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

fn data_to_html_data(data: &HashMap<String, String>) -> String {
    data.iter()
        .map(|(key, value)| format!("data-{}=\"{}\"", key, value))
        .collect::<Vec<String>>()
        .join(" ")
}

fn style_to_html_style(style: &Style) -> String {
    let mut styles = Vec::new();

    styles.push(format!("font-style: {}", style.font_style));
    styles.push(format!("font-weight: {}", style.font_weight));
    styles.push(format!("font-size: {}", style.font_size));

    if let Some(color) = &style.color {
        styles.push(format!("color: {}", color));
    }
    if let Some(background) = &style.background {
        styles.push(format!("background: {}", background));
    }
    if let Some(background_color) = &style.background_color {
        styles.push(format!("background-color: {}", background_color));
    }

    styles.push(format!(
        "text-decoration-line: {}",
        style.text_decoration_line.get_space_separated()
    ));
    styles.push(format!(
        "text-decoration-style: {}",
        style.text_decoration_style
    ));
    if let Some(text_decoration_color) = &style.text_decoration_color {
        styles.push(format!("text-decoration-color: {}", text_decoration_color));
    }

    if let Some(border_color) = &style.border_color {
        styles.push(format!("border-color: {}", border_color));
    }
    if let Some(border_style) = &style.border_style {
        styles.push(format!("border-style: {}", border_style));
    }
    if let Some(border_width) = &style.border_width {
        styles.push(format!("border-width: {}", border_width));
    }
    if let Some(border_radius) = &style.border_radius {
        styles.push(format!("border-radius: {}", border_radius));
    }
    if let Some(clip_path) = &style.clip_path {
        styles.push(format!("clip-path: {}", clip_path));
    }

    styles.push(format!("vertical-align: {}", style.vertical_align));
    styles.push(format!("text-align: {}", style.text_align));

    if let Some(text_emphasis) = &style.text_emphasis {
        styles.push(format!("text-emphasis: {}", text_emphasis));
    }
    if let Some(text_shadow) = &style.text_shadow {
        styles.push(format!("text-shadow: {}", text_shadow));
    }
    if let Some(margin) = &style.margin {
        styles.push(format!("margin: {}", margin));
    }
    if let Some(margin_top) = &style.margin_top {
        styles.push(format!("margin-top: {}", margin_top.get_value()));
    }
    if let Some(margin_right) = &style.margin_right {
        styles.push(format!("margin-right: {}", margin_right.get_value()));
    }
    if let Some(margin_bottom) = &style.margin_bottom {
        styles.push(format!("margin-bottom: {}", margin_bottom.get_value()));
    }
    if let Some(margin_left) = &style.margin_left {
        styles.push(format!("margin-left: {}", margin_left.get_value()));
    }

    if let Some(padding) = &style.padding {
        styles.push(format!("padding: {}", padding));
    }
    if let Some(padding_top) = &style.padding_top {
        styles.push(format!("padding-top: {}", padding_top));
    }
    if let Some(padding_right) = &style.padding_right {
        styles.push(format!("padding-right: {}", padding_right));
    }
    if let Some(padding_bottom) = &style.padding_bottom {
        styles.push(format!("padding-bottom: {}", padding_bottom));
    }
    if let Some(padding_left) = &style.padding_left {
        styles.push(format!("padding-left: {}", padding_left));
    }

    styles.push(format!("word-break: {}", style.word_break));
    styles.push(format!("white-space: {}", style.white_space));
    styles.push(format!("cursor: {}", style.cursor));
    styles.push(format!("list-style-type: {}", style.list_style_type));

    styles.join("; ")
}

/// Returns an opening tag, inner content, and a closing tag name.
fn get_complex_content_type_tags(content_type: &ComplexContentType) -> (String, String, String) {
    match content_type {
        ComplexContentType::String(s) => ("p".to_string(), s.clone(), "p".to_string()),
        ComplexContentType::Link(href) => (
            format!("a href=\"{}\"", href),
            String::new(),
            "a".to_string(),
        ),
        ComplexContentType::Image { image } => (
            format!("img src=\"{}\" alt=\"image\"", image.path),
            String::new(),
            String::new(),
        ),
        ComplexContentType::Spacing => ("br".to_string(), String::new(), String::new()),
        ComplexContentType::OrderedList => ("ol".to_string(), String::new(), "ol".to_string()),
        ComplexContentType::UnorderedList => ("ul".to_string(), String::new(), "ul".to_string()),
        ComplexContentType::ListItem => ("li".to_string(), String::new(), "li".to_string()),
        ComplexContentType::Details => {
            ("details".to_string(), String::new(), "details".to_string())
        }
        ComplexContentType::Summary => {
            ("summary".to_string(), String::new(), "summary".to_string())
        }
        ComplexContentType::Span => ("span".to_string(), String::new(), "span".to_string()),
        ComplexContentType::Div => ("div".to_string(), String::new(), "div".to_string()),
        ComplexContentType::Ruby => ("ruby".to_string(), String::new(), "ruby".to_string()),
        ComplexContentType::Rt => ("rt".to_string(), String::new(), "rt".to_string()),
        ComplexContentType::Rp => ("rp".to_string(), String::new(), "rp".to_string()),
        ComplexContentType::Table => ("table".to_string(), String::new(), "table".to_string()),
        ComplexContentType::Thead => ("thead".to_string(), String::new(), "thead".to_string()),
        ComplexContentType::Tbody => ("tbody".to_string(), String::new(), "tbody".to_string()),
        ComplexContentType::Tfoot => ("tfoot".to_string(), String::new(), "tfoot".to_string()),
        ComplexContentType::Tr => ("tr".to_string(), String::new(), "tr".to_string()),
        ComplexContentType::Td { col_span, row_span } => {
            let mut tag = String::from("td");
            if let Some(cs) = col_span {
                tag.push_str(&format!(" colspan=\"{}\"", cs));
            }
            if let Some(rs) = row_span {
                tag.push_str(&format!(" rowspan=\"{}\"", rs));
            }
            (tag, String::new(), "td".to_string())
        }
        ComplexContentType::Th { col_span, row_span } => {
            let mut tag = String::from("th");
            if let Some(cs) = col_span {
                tag.push_str(&format!(" colspan=\"{}\"", cs));
            }
            if let Some(rs) = row_span {
                tag.push_str(&format!(" rowspan=\"{}\"", rs));
            }
            (tag, String::new(), "th".to_string())
        }
        ComplexContentType::Unknown => (String::new(), String::new(), String::new()),
    }
}
