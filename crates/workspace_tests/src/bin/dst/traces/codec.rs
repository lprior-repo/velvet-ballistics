use super::{Error, HEADER, MAX_BYTES, MAX_OPS, Op, Writer, check_size, storage};
pub(crate) fn parse(text: &str, writer: Writer) -> Result<Vec<Op>, Error> {
    if text.len() > MAX_BYTES {
        return Err(Error::Size);
    }
    let mut lines = text.lines();
    if lines.next() != Some(header(writer)) {
        return Err(Error::Header);
    }
    let mut ops = Vec::new();
    for line in lines {
        if ops.len() == MAX_OPS {
            return Err(Error::Size);
        }
        ops.push(match line {
            "submit" => Op::Submit,
            "ack" => Op::Ack,
            "drop" => Op::Drop,
            "restart" => Op::Restart,
            "sync_fail" if writer != Writer::Storage => Op::SyncFail,
            "inspect" => Op::Inspect,
            _ => return Err(Error::Operation),
        });
    }
    check_size(ops.len())?;
    Ok(ops)
}

pub(crate) fn encode(ops: &[Op], writer: Writer) -> Result<String, Error> {
    check_size(ops.len())?;
    let mut text = format!("{}\n", header(writer));
    for op in ops {
        text.push_str(match op {
            Op::Submit => "submit\n",
            Op::Ack => "ack\n",
            Op::Drop => "drop\n",
            Op::Restart => "restart\n",
            Op::SyncFail if writer == Writer::Storage => return Err(Error::Operation),
            Op::SyncFail => "sync_fail\n",
            Op::Inspect => "inspect\n",
        });
    }
    Ok(text)
}

fn header(writer: Writer) -> &'static str {
    match writer {
        Writer::Storage => storage::HEADER,
        _ => HEADER,
    }
}
