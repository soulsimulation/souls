// The test files that no job runs (tool-tests.mjs, #8840), by name, so that a new file beside them is caught.

/** A person starts these; each with the reason. */
export const BY_HAND = {
  'tools/world-launcher/deploy/retention.test.sh': 'holds the clean-up of the old release host, which has GNU tools; run before that script is changed',
};
