---
type: internal
---
Old engine, step 2 of 9: the folders under `mars/` that nothing the page loads reaches are deleted (`mars/viewer/deploy`, `mars/viewer/e2e`, `mars/viewer/experiments`, `mars/docs/engineering`, `mars/scripts/*.py`, `mars/components`), with the viewer's scripts that ran them and the e2e baselines in the asset manifest. `mars/viewer/simulation` stays: the viewer's static build, which serves the people's character set to every world, still imports it.
