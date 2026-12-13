pub(super) fn read_transcript_input(
    path: &std::path::Path,
) -> molten::failures::Result<molten::narratives::TranscriptArtifact> {
    let text = std::fs::read_to_string(path).map_err(molten::failures::Failure::from)?;
    if let Ok(value) = molten::codec::parse_text(&text)
        && let Ok(transcript) = molten::narratives::parse_transcript_artifact(&value)
    {
        return Ok(transcript);
    }
    molten::narratives::parse_markdown(&text, &molten::narratives::TranscriptParseInput::empty())
}
