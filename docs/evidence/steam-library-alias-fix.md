Steam library alias follow-up, 2026-11-30

User reported a protocol-7 Update 28 helper and the local error “Steam has multiple installed copies of this map.” No corresponding create request reached the VPS. The resolver compared lexical paths, so registry, default Steam root, and libraryfolders paths could count the same physical library repeatedly. This is a confirmed code defect; the user's actual filesystem has not been inspected directly.

Canonical physical path keys now deduplicate both library discovery and installed map targets. Windows keys normalize case and separators; filesystem operations retain their original paths. Distinct ambiguous installs still fail rather than silently choosing a revision. Helper protocol 8 identifies this change. Development artifact instructions explain running in a separate complete folder instead of replacing a managed bootstrap alone.

Validation: 60 Rust tests passed on Linux, including path normalization, repeated roots, a physical symlink alias, and rejection of genuinely separate installations. Real HTTPS directory health returned status ok. No VPS configuration, database, credentials, worker, or active match was changed by this client-only fix. Windows CI and an actual outside-player Workshop join are separate checks; neither is implied by these tests.
