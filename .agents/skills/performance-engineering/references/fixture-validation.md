# Benchmark fixture validation checklist

- Assert expected page/document/block/row counts and distribution, not just a
  scenario label; a wrong multiplier misreports order-of-magnitude results.
- Record fixture history depth, property/schema overhead, nested structure and
  serialized state size.
- Distinguish fixture construction/setup time from measured operation time; a
  quadratic fixture can masquerade as production cost.
- Keep correctness assertions in benchmark tests (round trips, convergence,
  exact content) so fast wrong data fails.
- Assert the exact expected final text/title and durable projection after all
  measured mutations, and assert projection/snapshot load counts for warm,
  cold, peer-invalidated and failed-write recovery workloads.
- Use meaningful sample populations (>=20 per workload) with nearest-rank
  percentiles; report sample counts, and separate incremental CRDT updates
  from full-state document updates with payload-byte metrics.
