//! The prepared city packs besides Vienna, compiled into the binary.

use crate::packs::EmbeddedFiles;

/// The first file of each is its manifest.
pub(crate) const PACKS: &[EmbeddedFiles] = &[
    &[
        ("pack.toml", include_str!("../../../packs/london/pack.toml")),
        (
            "spaces/south-london-makerspace.toml",
            include_str!("../../../packs/london/spaces/south-london-makerspace.toml"),
        ),
        (
            "spaces/london-hackspace.toml",
            include_str!("../../../packs/london/spaces/london-hackspace.toml"),
        ),
        (
            "spaces/blackhorse-workshop.toml",
            include_str!("../../../packs/london/spaces/blackhorse-workshop.toml"),
        ),
        (
            "spaces/bloqs.toml",
            include_str!("../../../packs/london/spaces/bloqs.toml"),
        ),
    ],
    &[
        ("pack.toml", include_str!("../../../packs/paris/pack.toml")),
        (
            "spaces/cite-des-sciences-fab-lab.toml",
            include_str!("../../../packs/paris/spaces/cite-des-sciences-fab-lab.toml"),
        ),
        (
            "spaces/villette-makerz.toml",
            include_str!("../../../packs/paris/spaces/villette-makerz.toml"),
        ),
        (
            "spaces/la-verriere.toml",
            include_str!("../../../packs/paris/spaces/la-verriere.toml"),
        ),
        (
            "spaces/ici-montreuil.toml",
            include_str!("../../../packs/paris/spaces/ici-montreuil.toml"),
        ),
        (
            "spaces/l-etablisienne.toml",
            include_str!("../../../packs/paris/spaces/l-etablisienne.toml"),
        ),
    ],
    &[
        (
            "pack.toml",
            include_str!("../../../packs/new-york/pack.toml"),
        ),
        (
            "spaces/makerspace-nyc-brooklyn.toml",
            include_str!("../../../packs/new-york/spaces/makerspace-nyc-brooklyn.toml"),
        ),
        (
            "spaces/makerspace-nyc-staten-island.toml",
            include_str!("../../../packs/new-york/spaces/makerspace-nyc-staten-island.toml"),
        ),
        (
            "spaces/fat-cat-fab-lab.toml",
            include_str!("../../../packs/new-york/spaces/fat-cat-fab-lab.toml"),
        ),
        (
            "spaces/nyc-resistor.toml",
            include_str!("../../../packs/new-york/spaces/nyc-resistor.toml"),
        ),
        (
            "spaces/hack-manhattan.toml",
            include_str!("../../../packs/new-york/spaces/hack-manhattan.toml"),
        ),
    ],
];
