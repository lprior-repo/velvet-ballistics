# Budget corpus

Case count: 2.

The `divide` pair uses the canonical example and its host contract. The costliest route is 158 work units: host requires 21, program requires 21, choice guard 21, `never` 21, `div_floor` 30, program ensures 22, and host ensures 22. The contracts set `work_units` to 158 and 157. Every comparison includes its operator's `1+L` charge and its selected operands' evaluation charges; states, routes, and literals add zero under the build-guide rulings.

The recorded worst cases include only resources with decidable numeric totals. Implementation-defined engine memory and history bytes are omitted. Checker fuel, solver resource, exact history-record counts, cleanup reserves, output encoding bytes, and non-computational elapsed time remain open and are not guessed.
