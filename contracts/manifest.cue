package validation

contract_registry: {
	[string]: {
		path: string
		schema_version: string
		kind: "cli_envelope" | "ui_tokens" | "accepted_artifacts" | "evidence_bundle" | "diagnostics" | "gate_output"
		last_validated: string // ISO8601
	}
}
