use crate::Result;

pub(crate) fn u8_at(data: &[u8], at: usize) -> Result<u8> {
    let [byte] = chunk(data, at)?;
    Ok(byte)
}

pub(crate) fn u16_le(data: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(chunk(data, at)?))
}

pub(crate) fn u32_le(data: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(chunk(data, at)?))
}

pub(crate) fn u32_be(data: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(chunk(data, at)?))
}

pub(crate) fn i32_le(data: &[u8], at: usize) -> Result<i32> {
    Ok(i32::from_le_bytes(chunk(data, at)?))
}

pub(crate) fn f64_le(data: &[u8], at: usize) -> Result<f64> {
    let value = f64::from_le_bytes(chunk(data, at)?);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("byte {at} does not hold a finite number").into())
    }
}

pub(crate) fn slice(data: &[u8], at: usize, length: usize) -> Result<&[u8]> {
    at.checked_add(length)
        .and_then(|end| data.get(at..end))
        .ok_or_else(|| format!("the data ends before byte {at} plus {length}").into())
}

fn chunk<const N: usize>(data: &[u8], at: usize) -> Result<[u8; N]> {
    Ok(slice(data, at, N)?.try_into()?)
}
