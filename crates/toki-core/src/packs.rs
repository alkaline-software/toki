//! The faces this product fetches, each pack with its size and SHA-256,
//! and the release they are on. Written by the studio's standards
//! (`scripts/font-packs.R --rust`): run that again, edit nothing here.

use crate::faces::Pack;

pub const RELEASE: &str = "https://github.com/alkaline-software/standards/releases/download/fonts-v1";

pub const PACKS: &[Pack] = &[
    Pack { key: "source-serif", bytes: 304775, sha256: "f704031b8bd3ae94409da4f219fadf15a1248669c8e59949ba4dde2a399b3e73" },
    Pack { key: "literata", bytes: 330416, sha256: "9dbb1ac0c0fba0d88ed557d1c46c46d44c858c22342bf57c6de44ced4bafa2de" },
    Pack { key: "newsreader", bytes: 246170, sha256: "e802e7c64c0347a80b305bce3d77b615f4684c754f1333d048b58eb8989fcf83" },
    Pack { key: "lora", bytes: 271604, sha256: "d7fae96e03a7135fc940eaed76083db04e4abbe0857d84c92607f99058f096d6" },
    Pack { key: "source-sans", bytes: 414429, sha256: "9cc9bcbddc564a6cb2577e45cfe24457eb0668d411d4150e284fda397af0fa88" },
    Pack { key: "inter", bytes: 637450, sha256: "0544297443182d9416e9c456ad55583fcaae53231a3003e0ce6e154f0d47ce15" },
    Pack { key: "plex-sans", bytes: 410800, sha256: "607e35f4512da5c31102bb6415ef5c0331a16177225031c641d9d225145cac5c" },
    Pack { key: "geist", bytes: 152662, sha256: "350f4c0e4a0dadecd3d16b187c7db78aaa0fe8d084b3e8714ff244874ba8497c" },
    Pack { key: "noto-serif-sc", bytes: 19545980, sha256: "0b6165c4562d53d1f22aba1d29c2a1fe5f6fd19668a53135aeee038ede59cb2e" },
    Pack { key: "noto-sans-sc", bytes: 14652506, sha256: "df645c5b6f2a3336349f44f44278c1eb1858abe629dd7b259fabfecb951145ec" },
    Pack { key: "wenkai", bytes: 26174298, sha256: "5b17df3bd91f7de9743295cd96e3356f9cd0d12ffd682627b8e3b9a18688b118" },
];
