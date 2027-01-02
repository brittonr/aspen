use super::runner::*;

pub(crate) fn write_release_export_test_archive(
    output_dir: &std::path::Path,
    archive_path: &std::path::Path,
    manifest_path: Option<&std::path::Path>,
    member_refs: &[(String, String)],
) -> CliResult<()> {
    if let Some(parent) = archive_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let archive_file = std::fs::File::create(archive_path)?;
    let encoder = zstd::stream::write::Encoder::new(archive_file, 0)?;
    let mut builder = tar::Builder::new(encoder);
    if let Some(manifest_path) = manifest_path {
        append_release_export_test_bytes(
            &mut builder,
            "release-export-manifest.preserves",
            &std::fs::read(manifest_path)?,
        )?;
    }
    for (name, _) in member_refs {
        append_release_export_test_bytes(&mut builder, name, &std::fs::read(output_dir.join(name))?)?;
    }
    let encoder = builder.into_inner()?;
    encoder.finish()?;
    debug_assert!(archive_path.is_file());
    debug_assert!(manifest_path.is_none_or(|path| path.is_file()));
    Ok(())
}

pub(crate) struct ExtraArchiveMember<'a> {
    pub(crate) name: &'a str,
    pub(crate) bytes: &'a [u8],
}

pub(crate) fn write_release_export_test_archive_with_extra(
    output_dir: &std::path::Path,
    archive_path: &std::path::Path,
    manifest_path: &std::path::Path,
    member_refs: &[(String, String)],
    extra: ExtraArchiveMember<'_>,
) -> CliResult<()> {
    if let Some(parent) = archive_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let archive_file = std::fs::File::create(archive_path)?;
    let encoder = zstd::stream::write::Encoder::new(archive_file, 0)?;
    let mut builder = tar::Builder::new(encoder);
    append_release_export_test_bytes(
        &mut builder,
        "release-export-manifest.preserves",
        &std::fs::read(manifest_path)?,
    )?;
    for (name, _) in member_refs {
        append_release_export_test_bytes(&mut builder, name, &std::fs::read(output_dir.join(name))?)?;
    }
    append_release_export_test_bytes(&mut builder, extra.name, extra.bytes)?;
    let encoder = builder.into_inner()?;
    encoder.finish()?;
    debug_assert!(archive_path.is_file());
    debug_assert!(!extra.name.is_empty());
    Ok(())
}

pub(crate) fn write_release_export_test_archive_with_tamper(
    output_dir: &std::path::Path,
    archive_path: &std::path::Path,
    manifest_path: &std::path::Path,
    member_refs: &[(String, String)],
) -> CliResult<()> {
    let first = member_refs.first().ok_or_else(|| test_error("release export test needs a member"))?;
    if let Some(parent) = archive_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let archive_file = std::fs::File::create(archive_path)?;
    let encoder = zstd::stream::write::Encoder::new(archive_file, 0)?;
    let mut builder = tar::Builder::new(encoder);
    append_release_export_test_bytes(
        &mut builder,
        "release-export-manifest.preserves",
        &std::fs::read(manifest_path)?,
    )?;
    for (name, _) in member_refs {
        if name == &first.0 {
            append_release_export_test_bytes(&mut builder, name, b"tampered release evidence")?;
        } else {
            append_release_export_test_bytes(&mut builder, name, &std::fs::read(output_dir.join(name))?)?;
        }
    }
    let encoder = builder.into_inner()?;
    encoder.finish()?;
    debug_assert!(archive_path.is_file());
    debug_assert!(manifest_path.is_file());
    Ok(())
}

pub(crate) fn write_release_export_test_archive_with_duplicate(
    output_dir: &std::path::Path,
    archive_path: &std::path::Path,
    manifest_path: &std::path::Path,
    member_refs: &[(String, String)],
) -> CliResult<()> {
    let first = member_refs.first().ok_or_else(|| test_error("release export test needs a member"))?;
    if let Some(parent) = archive_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let archive_file = std::fs::File::create(archive_path)?;
    let encoder = zstd::stream::write::Encoder::new(archive_file, 0)?;
    let mut builder = tar::Builder::new(encoder);
    append_release_export_test_bytes(
        &mut builder,
        "release-export-manifest.preserves",
        &std::fs::read(manifest_path)?,
    )?;
    for (name, _) in member_refs {
        append_release_export_test_bytes(&mut builder, name, &std::fs::read(output_dir.join(name))?)?;
    }
    append_release_export_test_bytes(&mut builder, &first.0, &std::fs::read(output_dir.join(&first.0))?)?;
    let encoder = builder.into_inner()?;
    encoder.finish()?;
    debug_assert!(archive_path.is_file());
    debug_assert!(manifest_path.is_file());
    Ok(())
}

pub(crate) fn append_release_export_test_bytes<W: std::io::Write>(
    builder: &mut tar::Builder<W>,
    name: &str,
    bytes: &[u8],
) -> CliResult<()> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o444);
    header.set_uid(0);
    header.set_gid(0);
    header.set_mtime(0);
    header.set_cksum();
    builder.append_data(&mut header, name, std::io::Cursor::new(bytes))?;
    Ok(())
}
