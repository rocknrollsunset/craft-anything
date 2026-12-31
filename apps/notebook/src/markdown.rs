use egui::{RichText, Ui};

/// Draw a small Markdown preview: headings, lists, bold, italic and inline code.
pub fn preview(ui: &mut Ui, source: &str) {
    if source.trim().is_empty() {
        ui.label(RichText::new("Nothing to preview yet.").italics().weak());
        return;
    }
    for line in source.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            ui.add_space(6.0);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            ui.label(RichText::new(rest).strong().size(16.0));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            ui.label(RichText::new(rest).strong().size(18.0));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            ui.label(RichText::new(rest).strong().size(22.0));
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            ui.horizontal_wrapped(|ui| {
                ui.label("•");
                inline(ui, rest);
            });
        } else if let Some((n, rest)) = numbered(trimmed) {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{n}."));
                inline(ui, rest);
            });
        } else {
            inline(ui, trimmed);
        }
    }
}

fn numbered(line: &str) -> Option<(&str, &str)> {
    let (n, rest) = line.split_once(". ")?;
    if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) { Some((n, rest)) } else { None }
}

fn inline(ui: &mut Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans(text) {
            let mut rich = RichText::new(span.text);
            if span.bold {
                rich = rich.strong();
            }
            if span.italic {
                rich = rich.italics();
            }
            if span.code {
                rich = rich.monospace();
            }
            ui.label(rich);
        }
    });
}

struct Span {
    text: String,
    bold: bool,
    italic: bool,
    code: bool,
}

fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut buf = String::new();
    let mut bold = false;
    let mut italic = false;
    let mut code = false;
    let flush = |buf: &mut String, bold: bool, italic: bool, code: bool, out: &mut Vec<Span>| {
        if !buf.is_empty() {
            out.push(Span { text: std::mem::take(buf), bold, italic, code });
        }
    };
    while i < chars.len() {
        if chars[i] == '`' {
            flush(&mut buf, bold, italic, code, &mut out);
            code = !code;
            i += 1;
            continue;
        }
        if !code && i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            flush(&mut buf, bold, italic, code, &mut out);
            bold = !bold;
            i += 2;
            continue;
        }
        if !code && chars[i] == '*' {
            flush(&mut buf, bold, italic, code, &mut out);
            italic = !italic;
            i += 1;
            continue;
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut buf, bold, italic, code, &mut out);
    out
}
