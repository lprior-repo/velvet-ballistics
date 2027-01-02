# Budget corpus

Case count: 2.

The `divide` pair uses the canonical example and its host contract. Under rulings 16 and 17, field selectors cost 1 each and host and program assertions are charged separately. The costliest route is 166 work units: host and program requires 2*22, choice guard 22, `never` 22, `div_floor` 32, and host and program ensures 2*23. The contracts set `work_units` to 166 and 165. States, routes and literals add zero; `cleanup_work` is separate.

The recorded worst cases include only resources with decidable numeric totals. Implementation-defined engine memory and history bytes are omitted. Checker fuel, solver resource, exact history-record counts, cleanup reserves, output encoding bytes, and non-computational elapsed time remain open and are not guessed.
