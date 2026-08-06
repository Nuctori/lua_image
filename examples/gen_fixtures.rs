//! Regenerates the test fixtures: `cargo run --example gen_fixtures`

fn main() {
    lua_image::fixtures::generate_fixtures("tests");
    println!("wrote tests/fixture.{{png,jpg,gif,webp,luma,rgb,odd,tiny,wide,16}}");
}
