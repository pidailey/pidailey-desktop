# Future package resource closure (not yet activated)

Store build candidate must use source-pinned Windows interpreter preparation
before Rust tests. Tauri 2.13.1 resolves the Windows resource directory to the
directory containing the executable. In MSIX staging, the sibling trees
local-workflow-static/, local-runtime/, windows-python/ must therefore be
copied from the exact reviewed source, verified against the shipped static
manifest and compiled pin, runtime manifest and immutable CPython member
hash/size pins. Verify all three trees again after MakeAppx unpack. Reject
extra/missing/corrupt files, unrecognized directories, symlink/reparse points.
Do not copy arbitrary target output or execute any staged binary as a
successful package verification criterion.

This candidate prepares an unsigned package only when actual identity exists;
it does not submit, sign, purchase, enroll, or publish. Store MSIX identity
runtime/ACL and certificate behavior must be tested separately.
