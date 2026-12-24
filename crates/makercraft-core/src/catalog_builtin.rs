//! Catalog packs compiled into the binary (E13): how-tos, a cookbook, references, a workflow
//! and a skin. The first file of each is its manifest. They are data like any other pack; a
//! user or project pack with the same kind and id replaces one of these.

use crate::packs::{EmbeddedFiles, MANIFEST_NAME};

pub(crate) const PACKS: &[EmbeddedFiles] = &[
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/makercraft-howtos/pack.toml"),
        ),
        (
            "kerf-test.md",
            include_str!("../../../packs/makercraft-howtos/kerf-test.md"),
        ),
        (
            "laser-job.md",
            include_str!("../../../packs/makercraft-howtos/laser-job.md"),
        ),
        (
            "mill-a-plate.md",
            include_str!("../../../packs/makercraft-howtos/mill-a-plate.md"),
        ),
    ],
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/laser-cut-boxes/pack.toml"),
        ),
        (
            "cookbook.md",
            include_str!("../../../packs/laser-cut-boxes/cookbook.md"),
        ),
    ],
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/maker-references/pack.toml"),
        ),
        (
            "links.toml",
            include_str!("../../../packs/maker-references/links.toml"),
        ),
    ],
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/drawing-to-laser-sheets/pack.toml"),
        ),
        (
            "workflow.toml",
            include_str!("../../../packs/drawing-to-laser-sheets/workflow.toml"),
        ),
    ],
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/paper-and-ink/pack.toml"),
        ),
        (
            "skin.toml",
            include_str!("../../../packs/paper-and-ink/skin.toml"),
        ),
    ],
];
