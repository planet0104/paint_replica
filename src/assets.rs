use crate::cvid::BgrTexture;
use crate::{Error, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Pencil,
    Brush,
    Chalk,
}

impl ToolKind {
    pub const ALL: [ToolKind; 3] = [ToolKind::Pencil, ToolKind::Brush, ToolKind::Chalk];

    pub fn label(self) -> &'static str {
        match self {
            ToolKind::Pencil => "铅笔",
            ToolKind::Brush => "画笔",
            ToolKind::Chalk => "粉笔",
        }
    }

    pub fn default_scale(self) -> f32 {
        match self {
            ToolKind::Pencil => 0.55,
            ToolKind::Brush => 0.28,
            ToolKind::Chalk => 0.32,
        }
    }

    pub fn stroke_spacing(self, stamp_size: f32) -> f32 {
        // 步进小于戳图直径，让相邻 stamp 大量重叠，避免方形拖影
        match self {
            ToolKind::Pencil => stamp_size * 0.08,
            ToolKind::Brush => stamp_size * 0.05,
            ToolKind::Chalk => stamp_size * 0.10,
        }
    }

    /// Maps to grnd/A-XX.pcx in the original game.
    pub fn grnd_index(self) -> u8 {
        match self {
            ToolKind::Pencil => 6,
            ToolKind::Brush => 1,
            ToolKind::Chalk => 3,
        }
    }
}

pub struct AssetLibrary {
    pub root: PathBuf,
    pub papers: Vec<BgrTexture>,
    pub grnds: Vec<BgrTexture>,
}

impl AssetLibrary {
    pub fn load(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        let paper_dir = root.join("paper");
        let grnd_dir = root.join("grnd");
        if !paper_dir.is_dir() {
            return Err(Error::MissingAsset(format!(
                "missing paper dir: {}",
                paper_dir.display()
            )));
        }
        if !grnd_dir.is_dir() {
            return Err(Error::MissingAsset(format!(
                "missing grnd dir: {}",
                grnd_dir.display()
            )));
        }

        let mut paper_files: Vec<_> = std::fs::read_dir(&paper_dir)
            .map_err(|e| Error::Io(e.to_string()))?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("dat"))
            })
            .collect();
        paper_files.sort_by_key(|e| e.path());

        let mut papers = Vec::new();
        for entry in paper_files {
            let data = std::fs::read(entry.path()).map_err(|e| Error::Io(e.to_string()))?;
            papers.push(
                crate::cvid::decompress_cvid_file(&data)
                    .map_err(Error::Decode)?,
            );
        }

        let mut grnds = Vec::new();
        for i in 1..=11 {
            let path = grnd_dir.join(format!("A-{i:02}.pcx"));
            if !path.exists() {
                return Err(Error::MissingAsset(format!("missing {}", path.display())));
            }
            let data = std::fs::read(&path).map_err(|e| Error::Io(e.to_string()))?;
            grnds.push(
                crate::cvid::decompress_cvid_file(&data)
                    .map_err(Error::Decode)?,
            );
        }

        if papers.is_empty() {
            return Err(Error::MissingAsset("no paper/*.dat loaded".into()));
        }

        Ok(Self {
            root,
            papers,
            grnds,
        })
    }

    pub fn paper_count(&self) -> usize {
        self.papers.len()
    }

    pub fn paper(&self, index: usize) -> &BgrTexture {
        &self.papers[index.min(self.papers.len() - 1)]
    }

    pub fn grnd_for_tool(&self, tool: ToolKind) -> &BgrTexture {
        let idx = (tool.grnd_index() as usize).saturating_sub(1);
        &self.grnds[idx.min(self.grnds.len() - 1)]
    }
}
