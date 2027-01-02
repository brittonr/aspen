/// Maximum number of durable nonce records decoded from a single ledger file.
const MAX_DURABLE_NONCE_LEDGER_RECORDS: usize = 16_384;

pub(super) fn encode_ledger_records(records: &[super::DurableNonceRecord]) -> String {
    let mut out = String::with_capacity(usize::saturating_add(64, records.len().saturating_mul(192)));
    out.push_str(super::DURABLE_NONCE_LEDGER_HEADER);
    out.push('\n');
    for record in records {
        write_ledger_record(&mut out, record);
    }
    out
}

fn write_ledger_record(out: &mut String, record: &super::DurableNonceRecord) {
    let start_len = out.len();
    let disposition = match record.disposition {
        super::NonceDisposition::Reserved => "reserved",
        super::NonceDisposition::Consumed => "consumed",
    };
    out.push_str(&record.nonce_blake3);
    out.push('|');
    out.push_str(&record.token_id);
    out.push('|');
    out.push_str(&record.audience);
    out.push('|');
    out.push_str(&record.node_id);
    out.push('|');
    out.push_str(record.role.as_str());
    out.push('|');
    push_u64(out, record.config_epoch);
    out.push('|');
    push_u64(out, record.reserved_at_epoch);
    out.push('|');
    match record.consumed_at_epoch {
        Some(epoch) => push_u64(out, epoch),
        None => out.push('-'),
    }
    out.push('|');
    out.push_str(&record.token_digest_blake3);
    out.push('|');
    out.push_str(disposition);
    out.push('\n');
    debug_assert!(out.len() > start_len);
    debug_assert!(out.ends_with('\n'));
}

fn push_u64(out: &mut String, mut value: u64) {
    const DECIMAL_BASE: u64 = 10;
    const MAX_DECIMAL_DIGITS: usize = 20;
    if value == 0 {
        out.push('0');
        return;
    }
    let mut digits = [0_u8; MAX_DECIMAL_DIGITS];
    let mut idx = MAX_DECIMAL_DIGITS;
    while value > 0 && idx > 0 {
        idx = idx.saturating_sub(1);
        digits[idx] = match value % DECIMAL_BASE {
            0 => b'0',
            1 => b'1',
            2 => b'2',
            3 => b'3',
            4 => b'4',
            5 => b'5',
            6 => b'6',
            7 => b'7',
            8 => b'8',
            _ => b'9',
        };
        value /= DECIMAL_BASE;
    }
    debug_assert_eq!(value, 0);
    debug_assert!(idx < MAX_DECIMAL_DIGITS);
    for &byte in &digits[idx..] {
        out.push(char::from(byte));
    }
}

pub(super) fn decode_ledger_records(raw: &str) -> Result<Vec<super::DurableNonceRecord>, super::NonceStoreError> {
    let mut lines = raw.lines();
    let header = lines
        .next()
        .ok_or_else(|| super::NonceStoreError::CorruptLedger(String::from("missing ledger header")))?;
    if header != super::DURABLE_NONCE_LEDGER_HEADER {
        return Err(super::NonceStoreError::CorruptLedger(format!("unexpected ledger header `{header}`")));
    }
    let remaining_lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    if remaining_lines.len() > MAX_DURABLE_NONCE_LEDGER_RECORDS {
        return Err(super::NonceStoreError::CorruptLedger(format!(
            "ledger record count {} exceeds bound {MAX_DURABLE_NONCE_LEDGER_RECORDS}",
            remaining_lines.len()
        )));
    }
    let mut records = Vec::with_capacity(remaining_lines.len());
    for (idx, line) in remaining_lines.iter().copied().enumerate() {
        records.push(decode_ledger_record(idx, line)?);
    }
    debug_assert_eq!(records.len(), remaining_lines.len());
    debug_assert!(records.len() <= MAX_DURABLE_NONCE_LEDGER_RECORDS);
    Ok(records)
}

fn decode_ledger_record(idx: usize, line: &str) -> Result<super::DurableNonceRecord, super::NonceStoreError> {
    let mut parts = line.split('|');
    let nonce_blake3 = next_field(&mut parts, idx, "nonce_blake3")?;
    let token_id = next_field(&mut parts, idx, "token_id")?;
    let audience = next_field(&mut parts, idx, "audience")?;
    let node_id = next_field(&mut parts, idx, "node_id")?;
    let role_raw = next_field(&mut parts, idx, "role")?;
    let config_epoch_raw = next_field(&mut parts, idx, "config_epoch")?;
    let reserved_raw = next_field(&mut parts, idx, "reserved_at_epoch")?;
    let consumed_raw = next_field(&mut parts, idx, "consumed_at_epoch")?;
    let token_digest_blake3 = next_field(&mut parts, idx, "token_digest_blake3")?;
    let disposition_raw = next_field(&mut parts, idx, "disposition")?;
    let line_num = idx.saturating_add(2);
    if parts.next().is_some() {
        return Err(super::NonceStoreError::CorruptLedger(format!("line {line_num} has trailing fields")));
    }
    let role = super::BootstrapJoinRole::parse(role_raw)
        .map_err(|_| super::NonceStoreError::CorruptLedger(format!("line {line_num} has invalid role")))?;
    let config_epoch = config_epoch_raw
        .parse::<u64>()
        .map_err(|_| super::NonceStoreError::CorruptLedger(format!("line {line_num} has invalid config_epoch")))?;
    let reserved_at_epoch = reserved_raw
        .parse::<u64>()
        .map_err(|_| super::NonceStoreError::CorruptLedger(format!("line {line_num} has invalid reserved_at_epoch")))?;
    let consumed_at_epoch = if consumed_raw == "-" {
        None
    } else {
        Some(consumed_raw.parse::<u64>().map_err(|_| {
            super::NonceStoreError::CorruptLedger(format!("line {line_num} has invalid consumed_at_epoch"))
        })?)
    };
    let disposition = match disposition_raw {
        "reserved" => super::NonceDisposition::Reserved,
        "consumed" => super::NonceDisposition::Consumed,
        _ => return Err(super::NonceStoreError::CorruptLedger(format!("line {line_num} has invalid disposition"))),
    };
    debug_assert!(parts.next().is_none());
    debug_assert_eq!(consumed_at_epoch.is_none(), consumed_raw == "-");
    Ok(super::DurableNonceRecord {
        nonce_blake3: String::from(nonce_blake3),
        token_id: String::from(token_id),
        audience: String::from(audience),
        node_id: String::from(node_id),
        role,
        config_epoch,
        reserved_at_epoch,
        consumed_at_epoch,
        token_digest_blake3: String::from(token_digest_blake3),
        disposition,
    })
}

fn next_field<'a>(
    parts: &mut core::str::Split<'a, char>,
    idx: usize,
    field: &'static str,
) -> Result<&'a str, super::NonceStoreError> {
    parts
        .next()
        .ok_or_else(|| super::NonceStoreError::CorruptLedger(format!("line {} missing {field}", idx.saturating_add(2))))
}
