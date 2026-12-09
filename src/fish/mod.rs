//! Balık türleri: biçim, doku ve bunların işlemsel üretimi.

pub mod meshgen;
pub mod species;
pub mod texgen;

use meshgen::FishMesh;
use species::{Species, ALL_SPECIES};
use texgen::FishTextures;

pub struct SpeciesAssets {
    pub species: Species,
    pub mesh: FishMesh,
    pub tex: FishTextures,
    pub albedo_mips: Vec<Vec<u8>>,
    pub detail_mips: Vec<Vec<u8>>,
}

/// Bütün türlerin ağlarını ve dokularını üretir; türler ayrı iş parçacıklarında boyanır.
pub fn build_assets() -> Vec<SpeciesAssets> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = ALL_SPECIES
            .iter()
            .map(|id| {
                let id = *id;
                scope.spawn(move || {
                    let species = species::species(id);
                    let mesh = meshgen::generate(&species);
                    let tex = texgen::paint(&species, mesh.eye_uv);
                    let albedo_mips = texgen::mip_chain(&tex.albedo, tex.size, true);
                    let detail_mips = texgen::mip_chain(&tex.detail, tex.size, false);
                    SpeciesAssets { species, mesh, tex, albedo_mips, detail_mips }
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("tür üretimi çöktü")).collect()
    })
}
