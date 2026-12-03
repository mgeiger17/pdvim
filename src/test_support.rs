use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

pub struct TestDir(pub PathBuf);
impl TestDir {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "pdvim-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    pub fn pdf(&self, name: &str) -> PathBuf {
        self.pdf_version(name, "Alpha", 3)
    }
    pub fn pdf_version(&self, name: &str, word: &str, pages: usize) -> PathBuf {
        assert!((1..=3).contains(&pages));
        assert!(word.chars().all(|c| c.is_ascii_alphanumeric()));
        let content = format!(
            "BT /F1 24 Tf 50 700 Td ({word} beta Pdvim) Tj 0 -40 Td (Second line {word}) Tj ET"
        );
        let kids = (3..3 + pages)
            .map(|id| format!("{id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ");
        let objects=[
            "<< /Type /Catalog /Pages 2 0 R /Outlines 9 0 R /Names << /Dests << /Names [(later) [5 0 R /Fit]] >> >> >>".to_owned(),
            format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 6 0 R >> >> /Contents 7 0 R /Annots [13 0 R 14 0 R 15 0 R] >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 1000] /Resources << /Font << /F1 6 0 R >> >> /Contents 7 0 R >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Rotate 90 /Resources << /Font << /F1 6 0 R >> >> /Contents 7 0 R /Annots [13 0 R] >>".to_owned(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream",content.len()),
            "<< /Title (Pdvim test) >>".to_owned(),
            "<< /Type /Outlines /First 10 0 R /Last 12 0 R /Count 3 >>".to_owned(),
            "<< /Title (First chapter) /Parent 9 0 R /Next 12 0 R /First 11 0 R /Last 11 0 R /Count 1 /Dest [3 0 R /XYZ 0 800 0] >>".to_owned(),
            "<< /Title (Nested chapter) /Parent 10 0 R /Dest [4 0 R /XYZ 0 700 0] >>".to_owned(),
            "<< /Title (Last chapter) /Parent 9 0 R /Prev 10 0 R /Dest [5 0 R /Fit] >>".to_owned(),
            "<< /Type /Annot /Subtype /Link /Rect [50 685 300 730] /Border [0 0 0] /Dest [4 0 R /XYZ 0 700 null] >>".to_owned(),
            "<< /Type /Annot /Subtype /Link /Rect [50 640 300 675] /Border [0 0 0] /A << /S /GoTo /D (later) >> >>".to_owned(),
            "<< /Type /Annot /Subtype /Link /Rect [50 590 300 620] /Border [0 0 0] /A << /S /Launch /F (untrusted-command) >> >>".to_owned(),
        ];
        let mut pdf = String::from("%PDF-1.7\n");
        let mut offsets = vec![0];
        for (i, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", i + 1));
        }
        let xref = pdf.len();
        pdf.push_str(&format!(
            "xref\n0 {}\n0000000000 65535 f \n",
            objects.len() + 1
        ));
        for offset in offsets.iter().skip(1) {
            pdf.push_str(&format!("{offset:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        ));
        let path = self.0.join(name);
        std::fs::write(&path, pdf).unwrap();
        path
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
