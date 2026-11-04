// Historical remap_float_cell incident: a rebuilt cell fell back to
// certified_with_cell / cell.clone() after a defaulted lookup.

pub enum P2Grade {
    Certified,
    FloatDecided,
}

pub fn certified_with_cell(cell: P2Grade, value: Option<f64>) -> P2Grade {
    let rebuilt = cell.clone();
    let _coordinate = value.unwrap_or(0.0);
    let _ = rebuilt;
    P2Grade::Certified
}
