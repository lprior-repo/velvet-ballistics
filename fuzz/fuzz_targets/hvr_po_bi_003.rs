#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let result = fuzz_lib::boundary_inventory::parse_inventory(data);
    match result {
        Ok(inventory) => {
            assert_eq!(inventory.schema_version, Some(1));
            for record in inventory.records {
                assert!(
                    !record.id.is_empty(),
                    "parsed boundary id must not be empty"
                );
                assert!(
                    !record.source_path.as_os_str().is_empty(),
                    "parsed boundary source path must not be empty"
                );
            }
        }
        Err(error) => {
            assert!(
                matches!(
                    error,
                    fuzz_lib::boundary_inventory::BoundaryInventoryError::InventoryParseFailure
                        | fuzz_lib::boundary_inventory::BoundaryInventoryError::SchemaVersionUnsupported
                        | fuzz_lib::boundary_inventory::BoundaryInventoryError::UnknownBoundaryClass
                ),
                "invalid inventory input must return a parser error"
            );
        }
    }
});
