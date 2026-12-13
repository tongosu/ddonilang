pub fn decode_source(buf: &[u8]) -> Result<String,String> {
    if buf.starts_with(&[0xef,0xbb,0xbf]) {
        return Err("E_SOURCE_UTF8_BOM_FORBIDDEN: 파일 앞의 BOM을 지우고 UTF-8(BOM 없음)으로 다시 저장하세요".into());
    }
    std::str::from_utf8(buf).map(str::to_owned)
        .map_err(|error|format!("E_SOURCE_UTF8_INVALID: 올바른 UTF-8이 아닙니다 (바이트 {})",error.valid_up_to()))
}
