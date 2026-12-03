use ab_glyph::FontRef;
use memmap2::Mmap;
use std::fs::File;
use std::path::PathBuf;

pub struct Fonts {
    pub text: FontRef<'static>,
    pub icons: FontRef<'static>,
}

pub fn load() -> Option<Fonts> {
    Some(Fonts {
        text: first_available(&["SegUIVar.ttf", "segoeui.ttf"])?,
        icons: first_available(&["SegoeIcons.ttf", "segmdl2.ttf"])?,
    })
}

fn first_available(names: &[&str]) -> Option<FontRef<'static>> {
    let folder = PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
    names.iter().find_map(|name| {
        let file = File::open(folder.join(name)).ok()?;
        let map: &'static Mmap = Box::leak(Box::new(unsafe { Mmap::map(&file).ok()? }));
        FontRef::try_from_slice(map).ok()
    })
}
