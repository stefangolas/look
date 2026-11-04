// Known-good control: corrected_loop_uv's FaceRef::new(0, face) is recorded but
// its leaf face_trim is never read.

pub struct Face {
    pub id: u32,
}

pub struct FaceRef {
    pub face: u32,
    pub source: u32,
}

impl FaceRef {
    pub fn new(source: u32, face: &Face) -> Self {
        Self {
            face: face.id,
            source,
        }
    }
}

pub fn corrected_loop_uv(face: &Face) -> FaceRef {
    FaceRef::new(0, face)
}
