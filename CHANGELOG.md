# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/osmelmora/ui-behaviors/compare/v0.1.1...v0.2.0) - 2026-11-29

### Added

- *(input)* [**breaking**] add KeyRelease, secondary modifier, new keys, and slider key-up commits

### Fixed

- *(rune-ui-behaviors)* use platform primary modifier in tree tests

## [0.1.1](https://github.com/osmelmora/ui-behaviors/compare/v0.1.0...v0.1.1) - 2026-11-29

### Other

- *(rune-ui-behaviors)* pin Rune input, drag-repeat, and modal facts

## [0.1.0](https://github.com/osmelmora/ui-behaviors/releases/tag/v0.1.0) - 2026-11-29

### Added

- re-export rune and ui_behaviors, and open the docs with examples

### Other

- make TreeState and VirtualState read-only and add VirtualListbox::apply
- check licences, sources and advisories with cargo-deny
- keep the listbox's Input and Outcome in its module
- rename ValueRef::to_owned to to_value
- document every public item
- name the oldest Rust each crate builds on
- mark the types that can grow non_exhaustive
- license the workspace under MIT
- Rename the crates to ui-behaviors and rune-ui-behaviors
