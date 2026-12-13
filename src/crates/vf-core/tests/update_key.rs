//! The key built into the programs and the `openssl` command of the release workflow understand each other. The
//! fixture was signed with the real private key:
//! `openssl pkeyutl -sign -rawin -inkey <key> -in update_key.txt -out update_key.sig`. A new key needs a new fixture.

#[test]
fn a_signature_made_by_openssl_with_the_release_key_is_accepted() {
    let text: &[u8] = include_bytes!("update_key.txt");
    let signature: &[u8] = include_bytes!("update_key.sig");
    vf_core::update::verify_signature(text, signature).expect("the embedded key verifies the fixture");
    assert!(vf_core::update::verify_signature(b"something else", signature).is_err());
}
