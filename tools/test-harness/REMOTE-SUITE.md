# Retained collection evidence

The release driver's complete contract is documented in [Remote gate](../../docs/testing/remote-gate.md).

The current collector retains every group's `V0-assets.log` alongside its preflight log and copies the first group's
diagnostics into the serial layout. These expected per-group diagnostics do not collide; other duplicate files still
fail collection. A run whose collection did not complete (`suiteCompleted: false`) fails closed. The historical
recovery for the four-group collector, whose groups included the old server's V5 shards, left with apps/server (#2839).
