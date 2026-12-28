# D: admission, quota, budgets and gates

Numbers below are 1-based within the 142 D rows of `slice-4-decisions.tsv`. PO numbers abbreviate PO-VERUS. Proofs cover decisions on the inputs supplied by pinned production callers, not traversal correctness, replay state reconstruction, serialization or durability.

| Rows | Decision and scope |
|---|---|
| 1,12,79,104–106 | 270 positive ceilings and inclusive limits. |
| 2–3,11,56,97–98 | Existing shard_reservations capacity, run_lifetime deadline and runtime_quota reservation. |
| 4–5,91–93 | 271 entry bounds and gather composition. |
| 6–7,80–81,95 | 273 active widths and scaling, 284 maximum over arbitrary choices. Dependency construction dispatches on node type. |
| 8–10,82–90,94 | 272 lane boundaries, stops, join and forward edges. |
| 96,99–103 | Pending-child/cache scans and fast-path graph shape dispatch, not additional limit decisions. |
| 13–17,22–23,107 | 274 valid role, identity, binding and display requirements. |
| 18–20,24–26,108–109 | 275 receipt shape and issuance, 283 paired validity and record matching. |
| 21,49–50,116–117 | Existing gate_authorization and typed input dispatch. Separation uses high risk **or** distinct, not the inventory's conjunction. |
| 27,29,31,34,110–111,123 | 279 policy routing and required evidence. Catalog/storage verification delegated. Public admit_run used by workspace_tests/benches/velvet_ballistics.rs. |
| 28,30,32–33 | grants and compat boundary wrappers, existing capability_artifact_model digest and floor. |
| 35,40–41,43–46,112–114 | 276 opening, delegation, separation and terminal decisions. |
| 36–39,47–48,51,115,118 | 277 participant refusal priority and existing gate_window time bounds. |
| 42,52–54 | 278 receipt binding and authorization, event dispatch by caller. |
| 55,119 | 280 emergency override and fail-closed secret policy. |
| 57–58,120–121 | 281 strict tag/version and pinned persistence readback. |
| 59–62,122 | 282 checksum, policy support and evidence bindings. Schema/profile dispatch unchanged. |
| 63–69 | Wide sum/product and counters, interval occupancy, signed span and both branch conversions plus peak narrowing. |
| 70–78 | Fjall envelope roundtrip and corruption, accepted_artifact_decode fuzz target, Unicode receipt frames and both domains, canonical ticket/taint transcript and postcard artifact, policy and evidence oracles. |
| 124–142 | 124–126 lookup, widening and membership. 127–137 conversions and error maps. 138–142 event construction and error classification, including two already-refused missing-open cases. |

No production defect identified. All 15 new kernels passed Verus (73 verified). For each, a changed production decision failed its postcondition and a changed caller failed its pin. Checked D mutations directly with Verus and dst-verus, not the unrelated mutation suite. D Flux subset: 19 checked, none trusted or ignored, 14 planted bugs rejected.
