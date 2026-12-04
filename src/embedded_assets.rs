use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets/"]
pub struct EmbeddedAssets;

impl EmbeddedAssets {
    pub fn read_asset(rel_path: &str) -> Option<Vec<u8>> {
        let clean = rel_path.trim_start_matches('/');
        Self::get(clean).map(|f| f.data.into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::EmbeddedAssets;

    #[test]
    fn embedded_assets_include_default_skins() {
        let bytes = EmbeddedAssets::read_asset("skins/carterpcs.png")
            .expect("carterpcs.png must be embedded in binary");
        assert!(!bytes.is_empty());
    }
}
