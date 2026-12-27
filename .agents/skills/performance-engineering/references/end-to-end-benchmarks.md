# End-to-end measurement checklist

1. Name the measurement level: algorithm, adapter, service, complete transport
   request or user-visible durability/visibility.
2. For request paths, include lease acquisition, snapshot/projection
   reconciliation, authorization, dispatch, persistence and revision mirroring;
   measure warm/repeated and alternating-node/cold-reconciliation cases.
2a. Keep warm reads, cold reads, peer-invalidated reads, failed-write recovery
   and alternating-node writes as separate labelled workloads with projection
   load counters, so a cache hit is never averaged with a full snapshot reload.
2b. Separate incremental CRDT edits (encoded against the client's previous
   state vector) from full-state updates (encoded against a default empty
   vector) and print payload bytes alongside latency/allocation.
3. Assert that the optimized component remains dominant in the full operation;
   if not, instrument phases (staging, COPY/serialize, comparison, upsert,
   delete, commit/WAL) and report the breakdown.
4. Track allocation and latency together; never overwrite one with the other.
4a. Use at least 20 samples per workload and nearest-rank percentiles; state
   the sample count in output. Do not let p95 collapse to the maximum on tiny
   populations.
5. Assert fixture cardinality, committed mutation values, exact final
   persisted/projected content and expected snapshot-load counts; keep
   deterministic correctness tests free of timing assertions and document
   debug vs release profiles and recorded residuals.
