use super::name::Name;
use super::writer::Writer;
use super::{is_printable, Reader, Refused};

const AXIS_SIZE: usize = 8;

pub(crate) fn stat(data: &[u8], name: &Name) -> Result<Vec<u8>, Refused> {
    let mut table = Reader::new(data);
    let (major, minor) = (table.u16()?, table.u16()?);
    let (axis_size, axes) = (usize::from(table.u16()?), table.u16()?);
    let axes_offset = table.u32()? as usize;
    let (values, values_offset) = (table.u16()?, table.u32()? as usize);
    let fallback_name = if minor >= 1 { Some(table.u16()?) } else { None };
    let header_end = table.offset();
    if major != 1 {
        return Err(Refused);
    }
    let minor = minor.min(2);
    let part = |offset: usize, length: usize| {
        let is_inside =
            offset >= header_end && data.get(offset..).is_some_and(|rest| rest.len() >= length);
        is_inside.then_some(()).ok_or(Refused)
    };
    let name_id = |id: u16| name.ids.contains(&id).then_some(id).ok_or(Refused);
    let axis_index = |index: u16| (index < axes).then_some(index).ok_or(Refused);

    let mut axis_records = Vec::with_capacity(AXIS_SIZE * usize::from(axes));
    if axes > 0 {
        if axis_size < AXIS_SIZE {
            return Err(Refused);
        }
        part(axes_offset, axis_size * usize::from(axes))?;
    }
    for index in 0..usize::from(axes) {
        table.seek(axes_offset + index * axis_size);
        let tag = table.u32()?;
        if !is_printable(tag) {
            return Err(Refused);
        }
        axis_records.put_u32(tag);
        axis_records.put_u16(name_id(table.u16()?)?);
        axis_records.put_u16(table.u16()?);
    }

    if values > 0 {
        part(values_offset, 2 * usize::from(values))?;
    }
    let mut value_offsets = Vec::with_capacity(2 * usize::from(values));
    let mut value_records = Vec::new();
    for index in 0..usize::from(values) {
        table.seek(values_offset + 2 * index);
        let offset = usize::from(table.u16()?);
        table.seek(values_offset + offset);
        let new_offset = 2 * usize::from(values) + value_records.len();
        value_offsets.put_u16(new_offset.try_into().map_err(|_| Refused)?);

        let format = table.u16()?;
        value_records.put_u16(format);
        let first = table.u16()?;
        // The number of axes in format 4, otherwise the axis.
        value_records.put_u16(match format {
            1..=3 => axis_index(first)?,
            4 if minor >= 2 && first <= axes => first,
            _ => return Err(Refused),
        });
        value_records.put_u16(table.u16()? & 3);
        value_records.put_u16(name_id(table.u16()?)?);
        match format {
            1..=3 => {
                // The value, with its range or the value that it is linked to.
                for _ in 0..[1, 3, 2][usize::from(format) - 1] {
                    value_records.put_i32(table.i32()?);
                }
            }
            _ => {
                for _ in 0..first {
                    value_records.put_u16(axis_index(table.u16()?)?);
                    value_records.put_i32(table.i32()?);
                }
            }
        }
    }

    let new_header_end = if minor >= 1 { 20 } else { 18 };
    let mut out = Vec::with_capacity(data.len());
    out.put_u16(major);
    out.put_u16(minor);
    out.put_u16(AXIS_SIZE as u16);
    out.put_u16(axes);
    out.put_u32(if axes > 0 { new_header_end } else { 0 });
    out.put_u16(values);
    out.put_u32(if values > 0 {
        new_header_end + axis_records.len() as u32
    } else {
        0
    });
    if let Some(fallback_name) = fallback_name {
        out.put_u16(fallback_name);
    }
    out.extend_from_slice(&axis_records);
    out.extend_from_slice(&value_offsets);
    out.extend_from_slice(&value_records);
    Ok(out)
}
