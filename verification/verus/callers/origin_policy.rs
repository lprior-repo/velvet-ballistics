const CALLS: [&str; 1] = ["origin_policy::permits"];

#[path = "crates/vb_http/src/transport.rs"]
mod transport {
impl Resolver for PinnedResolver {
    fn resolve(
        &self,
        uri: &Uri,
        _config: &ureq::config::Config,
        _timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        if !origin_policy::permits(
            uri.authority() == self.uri.authority(),
            uri.scheme() == self.uri.scheme(),
        ) {
            return Err(ureq::Error::HostNotFound);
        }
        let mut addresses = self.empty();
        addresses
            .try_push(self.address)
            .map_err(|_| ureq::Error::HostNotFound)?;
        Ok(addresses)
    }
}
}
