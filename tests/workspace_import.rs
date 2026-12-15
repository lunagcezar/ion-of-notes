#![cfg(feature = "desktop")]

use ion_of_notes::model::BlockKind;
use ion_of_notes::workspace_import::read_import;

#[test]
fn imports_markdown_with_block_structure() {
    let path = std::env::temp_dir().join(format!("{}.md", uuid::Uuid::new_v4()));
    std::fs::write(&path, "# My plan\n\n## Tasks\n\n- [x] First task\n").unwrap();
    let result = read_import(&[path.clone()]);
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
    let result = read_import(&[root.clone()]);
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
    let result = read_import(&[path.clone()]);
    std::fs::remove_file(path).unwrap();
    let pages = result.unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[1].parent.as_deref(), Some(pages[0].id.as_str()));
}
