# Real public stream parts (#5720)

Each file is one part's bytes, unchanged, named by its number in its generation: copied from the public stream of the
conference case's world (`strangers-conference.mjs`, four fake minds) in one run on the test farm, of the commit that
added them. The first few follow each other from the start of the generation; each other one is the run's first part
with a link, an unlink, a set, a pose or an event. `strangers-conference.test.mjs` reads them with the judge's own
reader. A change to the stream's format that these no longer show adds new parts beside them; it never edits these.
