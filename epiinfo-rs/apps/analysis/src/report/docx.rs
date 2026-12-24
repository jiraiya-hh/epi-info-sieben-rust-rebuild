//! The report as a Word document (.docx): a zip of a few XML files.

use super::{picture, table_notes, Front, Part};
use epi_analysis::report::FrequencyOutput;
use std::io::Write;

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;
const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;
/// Word's own style names, so its outline, table of contents and themes work.
const STYLES: &str = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/></w:pPr><w:rPr><w:b/><w:sz w:val="40"/><w:szCs w:val="40"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/></w:pPr><w:rPr><w:color w:val="555555"/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Author"><w:name w:val="Author"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="360"/></w:pPr><w:rPr><w:color w:val="555555"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="320" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="60"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="Results"><w:name w:val="Results"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="120" w:after="200" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New" w:cs="Courier New"/><w:noProof/></w:rPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="TableText"><w:name w:val="Table text"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="20" w:after="20" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="TableNote"><w:name w:val="Table note"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="60" w:after="200"/></w:pPr><w:rPr><w:color w:val="555555"/><w:sz w:val="18"/><w:szCs w:val="18"/></w:rPr></w:style>
</w:styles>"#;

/// The text's width on an A4 page with margins of 2 cm, in points.
const TEXT_WIDTH: f64 = 482.0;
/// Word measures pictures in 1/12700 of a point.
const EMU: f64 = 12700.0;

/// The whole file. `pictures` are the graphs, in the order of `parts`.
pub(super) fn document(
	front: &Front,
	parts: &[Part],
	pictures: &[Vec<u8>],
) -> Result<Vec<u8>, String> {
	let mut body = String::new();
	for (style, text) in [
		("Title", &front.title),
		("Subtitle", &front.subtitle),
		("Author", &front.byline()),
	] {
		if !text.trim().is_empty() {
			body += &paragraph(style, text.trim());
		}
	}
	let mut graphs = 0;
	for part in parts {
		match part {
			Part::Heading(level, t) => {
				body += &paragraph(&format!("Heading{level}"), t)
			}
			Part::Paragraph(t) => body += &paragraph("Normal", t),
			Part::Lined(t) => body += &lined(t),
			Part::Table(t) => body += &table(t),
			Part::Graph(chart) => {
				graphs += 1;
				body += &graph(graphs, &chart.title);
			}
		}
	}
	let document = format!(
		r#"{XML}<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr></w:body></w:document>"#
	);
	let mut files: Vec<(String, Vec<u8>)> = vec![
		("[Content_Types].xml".into(), format!("{XML}{TYPES}").into_bytes()),
		("_rels/.rels".into(), format!("{XML}{RELS}").into_bytes()),
		("docProps/core.xml".into(), properties(front).into_bytes()),
		("word/document.xml".into(), document.into_bytes()),
		("word/styles.xml".into(), format!("{XML}{STYLES}").into_bytes()),
		("word/_rels/document.xml.rels".into(), links(pictures.len()).into_bytes()),
	];
	for (i, png) in pictures.iter().enumerate() {
		files.push((format!("word/media/graph{}.png", i + 1), png.clone()));
	}
	zipped(&files).map_err(|e| e.to_string())
}

fn zipped(files: &[(String, Vec<u8>)]) -> zip::result::ZipResult<Vec<u8>> {
	let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
	let options = zip::write::SimpleFileOptions::default()
		.compression_method(zip::CompressionMethod::Deflated);
	for (name, bytes) in files {
		zip.start_file(name.as_str(), options)?;
		zip.write_all(bytes)?;
	}
	Ok(zip.finish()?.into_inner())
}

/// What the document needs beside its text: the styles and the pictures.
fn links(pictures: usize) -> String {
	const KIND: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
	let mut links = format!(
		r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="styles" Type="{KIND}/styles" Target="styles.xml"/>"#
	);
	for n in 1..=pictures {
		links += &format!(
			r#"<Relationship Id="graph{n}" Type="{KIND}/image" Target="media/graph{n}.png"/>"#
		);
	}
	links + "</Relationships>"
}

/// The title and author that Word shows under File > Info.
fn properties(front: &Front) -> String {
	format!(
		r#"{XML}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>"#,
		esc(front.title.trim()),
		esc(front.author.trim())
	)
}

fn paragraph(style: &str, text: &str) -> String {
	format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{}</w:p>"#, run("", text))
}

fn run(properties: &str, text: &str) -> String {
	format!(
		r#"<w:r><w:rPr>{properties}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
		esc(text)
	)
}

/// A result lined up with spaces, in letters small enough for its longest line.
/// A short one is kept on one page.
fn lined(text: &str) -> String {
	let lines: Vec<&str> = text.lines().collect();
	let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1);
	// a letter of Courier New is 0.6 of its size wide; Word counts half points
	let half_points = (2.0 * TEXT_WIDTH / (0.6 * longest as f64)).floor().clamp(12.0, 18.0);
	let size = format!(r#"<w:sz w:val="{half_points}"/><w:szCs w:val="{half_points}"/>"#);
	let keep = if lines.len() <= 45 { "<w:keepLines/>" } else { "" };
	let runs: Vec<String> = lines.iter().map(|l| run(&size, l)).collect();
	format!(
		r#"<w:p><w:pPr><w:pStyle w:val="Results"/>{keep}</w:pPr>{}</w:p>"#,
		runs.join("<w:r><w:br/></w:r>")
	)
}

/// A table with a line above, under the headings and below, as journals have
/// it: names on the left, numbers on the right.
fn table(table: &FrequencyOutput) -> String {
	let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
	let mut out = String::from(
		r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblBorders><w:top w:val="single" w:sz="8" w:space="0" w:color="auto"/><w:bottom w:val="single" w:sz="8" w:space="0" w:color="auto"/></w:tblBorders><w:tblCellMar><w:left w:w="100" w:type="dxa"/><w:right w:w="100" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#,
	);
	out += &"<w:gridCol/>".repeat(columns);
	out += "</w:tblGrid>";
	for (i, row) in table.rows.iter().enumerate() {
		let heading = table.header_rows.contains(&i);
		out += "<w:tr><w:trPr><w:cantSplit/>";
		if heading && i == 0 {
			out += "<w:tblHeader/>"; // again at the top of the next page
		}
		out += "</w:trPr>";
		for column in 0..columns {
			let text = row.get(column).map_or("", String::as_str);
			out += &cell(text, column, heading);
		}
		out += "</w:tr>";
	}
	out += "</w:tbl>";
	// Word needs a paragraph after a table; the notes are it when there are any
	let notes = table_notes(table);
	if notes.is_empty() {
		out += &paragraph("TableNote", "");
	}
	out + &notes.iter().map(|n| paragraph("TableNote", n)).collect::<String>()
}

fn cell(text: &str, column: usize, heading: bool) -> String {
	let line = if heading {
		r#"<w:tcBorders><w:bottom w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tcBorders>"#
	} else {
		""
	};
	let side = if column == 0 { "left" } else { "right" };
	let bold = if heading { "<w:b/>" } else { "" };
	format!(
		r#"<w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/>{line}</w:tcPr><w:p><w:pPr><w:pStyle w:val="TableText"/><w:jc w:val="{side}"/></w:pPr>{}</w:p></w:tc>"#,
		run(bold, text)
	)
}

/// The picture of graph `n`, as wide as the text. Its title is read out to
/// people who cannot see it.
fn graph(n: usize, title: &str) -> String {
	let width = (TEXT_WIDTH * EMU).round();
	let height = (TEXT_WIDTH * EMU * picture::SIZE.1 / picture::SIZE.0).round();
	let title = esc(title);
	format!(
		r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{width}" cy="{height}"/><wp:docPr id="{n}" name="Graph {n}" descr="{title}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="graph{n}.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="graph{n}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
	)
}

/// Text for XML. Control characters, which XML forbids and data files can hold,
/// are left out: one of them would make the whole document unreadable.
fn esc(text: &str) -> String {
	let text: String = text
		.chars()
		.filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
		.collect();
	super::super::esc(&text).replace('"', "&quot;")
}
