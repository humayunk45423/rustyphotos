---
name: license-audit
description: Use before adding any dependency, model weight, dataset-derived asset, font, icon or audio file.
---
# Procedure
Read the license of code AND weights separately, plus training-data restrictions. Record source URL, commit, hash, license, date. Accept MIT, Apache-2.0, BSD, ISC, Zlib, MPL, LGPL (check obligations), CC0, CC-BY. Reject NC, ND, research-only, missing. Run `cargo deny check`.
