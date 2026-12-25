Synthetic test files, no game data. They were written by the original C# code of ForzaTech Studio
(`ModelBuilderService`, `CarbinFile`, `SwatchbinService`). The `.txt` files hold what the C# reader
(`ModelImporter`) gets out of each `.modelbin`, so the tests compare the Rust reader with the original.
