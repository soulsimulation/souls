---
type: fix
---
The two asset manifests the site serves at `/mars-assets/` no longer carry a development machine's folder paths: they are committed, cleaned, the release copies them instead of fetching the live ones, and a check fails a release or a controls run that would serve such a path.
