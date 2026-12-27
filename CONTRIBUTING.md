# Contributing

Bug reports and pull requests are welcome.

## Reporting a bug

Open an issue with your Windows version, the DriveScope version, whether you use the installed or
the portable copy, what you did, and what happened. Screenshots and CSV reports contain file names
and paths: remove anything you would not want public.

## Changing the code

1. Build as described in the [README](README.md#build-from-source).
2. Make the change, with a test that fails without it.
3. Run the tests. All must pass, and none moves a file of yours.

   ```powershell
   cargo test --workspace
   ```

   If you touched the window or setup, also run the checks that use the real ones. They keep to a folder of
   their own.

   ```powershell
   cargo build --release -p drivescope-app --features verify-hooks
   powershell -ExecutionPolicy Bypass -File test\verify-app.ps1
   powershell -ExecutionPolicy Bypass -File test\stress.ps1
   ```

   `installer\verify-installer.ps1` says at its top how to test setup beside an installed DriveScope.

Rules that decide a review:

- **Scanning never reads file contents and never changes a file.**
- **The only change to your files is moving selected ones to the Recycle Bin**, after you confirm.
  A change that is faster or handier but weakens a cleanup check is not accepted.
- Nothing is uploaded.
- Sizes are labelled honestly: estimates, partial totals and lower bounds say so.
- New third-party code needs a licence that fits Apache-2.0.

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) describes the layout, and
[docs/DESIGN.md](docs/DESIGN.md) how the program looks.

By contributing you agree that your work is licensed under Apache-2.0.
