# End-to-end measurement checklist

1. Name the measurement level: algorithm, adapter, service, complete transport
   request or user-visible durability/visibility.
2. For request paths, include lease acquisition, snapshot/projection
   reconciliation, authorization, dispatch, persistence and revision mirroring;
   measure warm/repeated and alternating-node/cold-reconciliation cases.
3. Assert that the optimized component remains dominant in the full operation;
   if not, instrument phases (staging, COPY/serialize, comparison, upsert,
   delete, commit/WAL) and report the breakdown.
4. Track allocation and latency together; never overwrite one with the other.
5. Keep deterministic correctness tests free of timing assertions and document
   debug vs release profiles and recorded residuals.
