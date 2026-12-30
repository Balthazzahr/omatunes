# OGG pager
[![Downloads](https://img.shields.io/crates/d/ogg_pager?style=for-the-badge&logo=rust)](https://crates.io/crates/ogg_pager)
[![Version](https://img.shields.io/crates/v/ogg_pager?style=for-the-badge&logo=rust)](https://crates.io/crates/ogg_pager)
[![Documentation](https://img.shields.io/badge/docs.rs-ogg_pager-informational?style=for-the-badge&logo=read-the-docs)](https://docs.rs/ogg_pager/)

A simple OGG page reader, creator, and paginator

Local vendored copy of crates.io `ogg_pager 0.6.1` with a hotfix in
`src/paginate.rs`: completed packets whose length is an exact multiple of 255
bytes now include the required terminating zero-length lacing segment. Without
it, `lofty` Opus tag rewrites could emit a corrupt Ogg page (255-byte gap,
CRC mismatch) when the rewritten `OpusTags` packet length was a multiple of 255.