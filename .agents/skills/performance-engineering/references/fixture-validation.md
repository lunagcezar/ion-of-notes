# Benchmark fixture validation checklist

- Assert expected page/document/block/row counts and distribution, not just a
  scenario label; a wrong multiplier misreports order-of-magnitude results.
- Record fixture history depth, property/schema overhead, nested structure and
  serialized state size.
- Distinguish fixture construction/setup time from measured operation time; a
  quadratic fixture can masquerade as production cost.
- Keep correctness assertions in benchmark tests (round trips, convergence,
  exact content) so fast wrong data fails.
