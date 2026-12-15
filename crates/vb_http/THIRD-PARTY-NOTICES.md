# Third-party data in vb_http

The Rustls feature of `ureq` uses [webpki-roots 1.0.12](https://crates.io/crates/webpki-roots/1.0.12)
for Mozilla’s trusted TLS root certificates. The webpki-roots project derives
this data from the [Common CA Database](https://www.ccadb.org/rootstores/usage#ccadb-data-usage-terms).

When redistributing this data, including in a binary, make the accompanying
[Community Data License Agreement – Permissive 2.0](LICENSE-CDLA-Permissive-2.0)
available with it as required by section 2.1.
