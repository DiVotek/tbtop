//! Table export writers (mirrors PHP `Http/Export/*`): CSV via the `csv` crate, XLSX via
//! `rust_xlsxwriter`. Cells follow `ExportCell`: `null` → empty, booleans → `Yes` / `No`,
//! numbers stay numbers, everything else is text.

use rust_xlsxwriter::{Format, Workbook, XlsxError};
use serde_json::Value;

/// Excel's cell text limit (PHP `XlsxWriter::MAX_CELL`).
const MAX_CELL: usize = 32_767;

pub const CSV_CONTENT_TYPE: &str = "text/csv; charset=UTF-8";
pub const XLSX_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// An export file format the client may ask for (`?format=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExportFormat {
    Csv,
    Xlsx,
}

impl ExportFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "csv" => Some(Self::Csv),
            "xlsx" => Some(Self::Xlsx),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Csv => CSV_CONTENT_TYPE,
            Self::Xlsx => XLSX_CONTENT_TYPE,
        }
    }
}

/// One exported cell.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
}

impl Cell {
    pub fn from_value(value: &Value) -> Self {
        match value {
            Value::Null => Self::Text(String::new()),
            Value::Bool(b) => Self::Text(crate::server::translate::text(if *b {
                "Yes"
            } else {
                "No"
            })),
            Value::Number(n) => n
                .as_f64()
                .filter(|f| f.is_finite())
                .map_or_else(|| Self::Text(n.to_string()), Self::Number),
            Value::String(s) => Self::Text(s.clone()),
            other => Self::Text(other.to_string()),
        }
    }

    fn csv_text(&self) -> String {
        match self {
            Self::Number(n) => format_number(*n),
            Self::Text(s) => guard_formula(s),
        }
    }
}

fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

/// A text cell a spreadsheet would run as a formula gets a leading apostrophe.
fn guard_formula(s: &str) -> String {
    match s.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{s}"),
        _ => s.to_string(),
    }
}

/// RFC 4180 CSV: UTF-8 with a BOM, comma separated, CRLF line ends.
pub fn encode_csv(headers: &[String], rows: &[Vec<Cell>]) -> Result<Vec<u8>, csv::Error> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::from("\u{FEFF}".as_bytes()));
    writer.write_record(headers.iter().map(|h| guard_formula(h)))?;
    for row in rows {
        writer.write_record(row.iter().map(Cell::csv_text))?;
    }
    writer.into_inner().map_err(|err| err.into_error().into())
}

/// A single-sheet workbook (`Sheet1`) with a bold header row.
pub fn encode_xlsx(headers: &[String], rows: &[Vec<Cell>]) -> Result<Vec<u8>, XlsxError> {
    let mut workbook = Workbook::new();
    let bold = Format::new().set_bold();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Sheet1")?;
    for (col, header) in headers.iter().enumerate() {
        sheet.write_string_with_format(0, col_index(col)?, xlsx_text(header), &bold)?;
    }
    for (r, row) in rows.iter().enumerate() {
        let r = u32::try_from(r + 1).map_err(|_| XlsxError::RowColumnLimitError)?;
        for (c, cell) in row.iter().enumerate() {
            let c = col_index(c)?;
            match cell {
                Cell::Number(n) => sheet.write_number(r, c, *n)?,
                Cell::Text(s) => sheet.write_string(r, c, xlsx_text(s))?,
            };
        }
    }
    workbook.save_to_buffer()
}

fn col_index(c: usize) -> Result<u16, XlsxError> {
    u16::try_from(c).map_err(|_| XlsxError::RowColumnLimitError)
}

/// Invalid XML 1.0 characters dropped, capped at Excel's limit.
fn xlsx_text(s: &str) -> String {
    s.chars()
        .filter(|c| {
            matches!(*c, '\t' | '\n' | '\r') || (*c >= ' ' && *c != '\u{FFFE}' && *c != '\u{FFFF}')
        })
        .take(MAX_CELL)
        .collect()
}

/// `attachment` Content-Disposition with an ASCII fallback and an RFC 5987 UTF-8 name.
pub fn attachment(filename: &str) -> String {
    let name = filename.replace(['/', '\\'], "_");
    let fallback: String = name
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() && !matches!(c, '"' | '%') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if fallback == name {
        return format!("attachment; filename=\"{name}\"");
    }
    let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    format!("attachment; filename=\"{fallback}\"; filename*=utf-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn csv_has_bom_crlf_quoting_and_formula_guard() {
        let rows = vec![vec![
            Cell::from_value(&json!("a,b")),
            Cell::from_value(&json!(3)),
            Cell::from_value(&json!(true)),
            Cell::from_value(&json!("=SUM(A1)")),
            Cell::from_value(&Value::Null),
        ]];
        let out = encode_csv(
            &[
                "Title".into(),
                "N".into(),
                "On".into(),
                "F".into(),
                "E".into(),
            ],
            &rows,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            "\u{FEFF}Title,N,On,F,E\r\n\"a,b\",3,Yes,'=SUM(A1),\r\n"
        );
    }

    #[test]
    fn xlsx_is_a_zip_workbook() {
        let bytes = encode_xlsx(&["Title".into()], &[vec![Cell::Number(1.5)]]).unwrap();
        assert_eq!(&bytes[..2], b"PK");
    }

    #[test]
    fn non_ascii_names_get_an_ascii_fallback() {
        assert_eq!(
            attachment("posts.csv"),
            "attachment; filename=\"posts.csv\""
        );
        assert!(attachment("пости.csv").contains("filename*=utf-8''"));
    }
}
