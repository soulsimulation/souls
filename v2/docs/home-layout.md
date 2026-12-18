# The layout of a Souls home: moved to the client

This page described the Soul client's home (the `.souls/` folder on its owner's machine): every file and folder the
client keeps there, which code writes it, whose it is, and whether an `upgrade` may change it. The client now lives in
its own repository, `soulsimulation/soul`, and so does that page:
[`soul: docs/home-layout.md`](https://github.com/soulsimulation/soul/blob/main/docs/home-layout.md). Its test (`src/home/layout.test.mjs` there) reads it, and a change that adds a
file to the home adds its row there. Nothing in this repository reads this page; it stays only so old links land.
