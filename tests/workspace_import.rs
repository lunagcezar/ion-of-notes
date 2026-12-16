#![cfg(feature = "desktop")]

use ion_of_notes::model::BlockKind;
use ion_of_notes::workspace_import::read_import;

#[test]
fn imports_markdown_with_block_structure() {
    let path = std::env::temp_dir().join(format!("{}.md", uuid::Uuid::new_v4()));
    std::fs::write(&path, "# My plan\n\n## Tasks\n\n- [x] First task\n").unwrap();
    let result = read_import(std::slice::from_ref(&path));
    std::fs::remove_file(path).unwrap();
    let pages = result.unwrap();
    assert_eq!(pages[0].title, "My plan");
    assert_eq!(pages[0].blocks[0].kind, BlockKind::Heading2);
    assert_eq!(pages[0].blocks[1].kind, BlockKind::Todo);
    assert!(pages[0].blocks[1].checked);
}

#[test]
fn imports_text_csv_and_a_nested_workspace_export() {
    use ion_of_notes::model::{Page, Workspace};
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&root).unwrap();
    let mut workspace = Workspace::new("Export example");
    workspace
        .add_page(Page::new("parent", "Parent", ""))
        .unwrap();
    let mut child = Page::new("child", "Child", "");
    child.parent = Some("parent".into());
    workspace.add_page(child).unwrap();
    for file in ion_of_notes::collab::export_workspace_content(&workspace) {
        let path = root.join(file.path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, file.content).unwrap();
    }
    std::fs::write(root.join("Contacts.csv"), "Name,Notes\nLuna,\"One, two\"\n").unwrap();
    std::fs::write(root.join("Notes.txt"), "Plain text").unwrap();
    let result = read_import(std::slice::from_ref(&root));
    std::fs::remove_dir_all(&root).unwrap();
    let pages = result.unwrap();
    assert_eq!(pages.len(), 4);
    let parent = pages.iter().find(|page| page.title == "Parent").unwrap();
    let child = pages.iter().find(|page| page.title == "Child").unwrap();
    assert_eq!(child.parent.as_deref(), Some(parent.id.as_str()));
    let csv = pages.iter().find(|page| page.title == "Contacts").unwrap();
    assert!(
        csv.blocks
            .iter()
            .any(|block| block.text.contains("One, two"))
    );
}

#[test]
fn imports_zip_in_memory_with_the_same_hierarchy_as_a_directory() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("{}.zip", uuid::Uuid::new_v4()));
    let mut archive = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name, text) in [("Parent.md", "# Parent"), ("Parent/Child.md", "# Child")] {
        archive
            .start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
        archive.write_all(text.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
    let result = read_import(std::slice::from_ref(&path));
    std::fs::remove_file(path).unwrap();
    let pages = result.unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[1].parent.as_deref(), Some(pages[0].id.as_str()));
}

#[test]
fn imports_html_word_epub_and_text_pdf() {
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&root).unwrap();
    std::fs::write(
        root.join("Web.html"),
        "<html><body><p>Web paragraph</p></body></html>",
    )
    .unwrap();
    write_zip(
        &root.join("Word.docx"),
        &[(
            "word/document.xml",
            r#"<w:document xmlns:w="urn:word"><w:body><w:p><w:r><w:t>Word &amp; text</w:t></w:r></w:p></w:body></w:document>"#,
        )],
    );
    write_zip(
        &root.join("Book.epub"),
        &[
            (
                "META-INF/container.xml",
                r#"<container><rootfile full-path="book/package.opf"/></container>"#,
            ),
            (
                "book/package.opf",
                r#"<package><manifest><item id="chapter" href="pages/chapter.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="chapter"/></spine></package>"#,
            ),
            (
                "book/pages/chapter.xhtml",
                "<html><body><p>Book chapter</p></body></html>",
            ),
        ],
    );
    std::fs::write(root.join("Paper.pdf"), text_pdf()).unwrap();
    let result = read_import(std::slice::from_ref(&root));
    std::fs::remove_dir_all(root).unwrap();
    let pages = result.unwrap();
    for (title, wanted) in [
        ("Web", "Web paragraph"),
        ("Word", "Word & text"),
        ("Book", "Book chapter"),
        ("Paper", "PDF paragraph"),
    ] {
        let page = pages.iter().find(|page| page.title == title).unwrap();
        assert!(
            page.blocks.iter().any(|block| block.text.contains(wanted)),
            "{title}"
        );
    }
}

fn write_zip(path: &std::path::Path, contents: &[(&str, &str)]) {
    use std::io::Write;
    let mut archive = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, text) in contents {
        archive
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(text.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
}

fn text_pdf() -> String {
    use std::fmt::Write;
    let content = "BT /F1 18 Tf 32 100 Td (PDF paragraph) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ];
    let mut output = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(output.len());
        writeln!(output, "{} 0 obj\n{object}\nendobj", index + 1).unwrap();
    }
    let xref = output.len();
    writeln!(output, "xref\n0 {}\n0000000000 65535 f ", offsets.len() + 1).unwrap();
    for offset in offsets {
        writeln!(output, "{offset:010} 00000 n ").unwrap();
    }
    write!(
        output,
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    )
    .unwrap();
    output
}
