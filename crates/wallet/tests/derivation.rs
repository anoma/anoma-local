//! The derivation layout of data-model.md: the SLIP-0010 vectors, the known answers of each role, and the errors of a
//! recovery phrase. An independent Python program of the layout computed the known answers: the BIP-39 seed with
//! PBKDF2, SLIP-0010 for NIST P-256 with each step hardened, and the HMAC-SHA512 reductions.

use anoma_arm::Scalar;
use anoma_arm::field::{to_bytes, to_hex};
use anoma_wallet::derivation::{
    DerivationError, DerivationSecret, PURPOSE, PhraseError, RecoveryPhrase, Role,
    grumpkin_secret_key,
};
use anoma_wallet::identity::InternalIdentity;
use bip0032::ExtendedPrivateKey;
use bip0032::curve::nist256p1::{Nist256p1Curve, P256Backend};
use bip0032::slip10::{Slip10MasterKey, Slip10NonHardenedDerivation};
use bip0032::{ChildNumber, DerivationPath};

type Curve = Nist256p1Curve<P256Backend>;

/// The phrase of the BIP-39 test vectors with the entropy zero: 23 times `abandon`, then `art`.
fn phrase() -> RecoveryPhrase {
    let words = [["abandon"; 23].as_slice(), &["art"]].concat().join(" ");
    words
        .parse()
        .expect("the phrase of the BIP-39 test vectors is valid")
}

/// The keys of key events 0 to 3 of identity 0: owner, nullifier, discovery, decryption, derivation key, chain code.
const KEY_EVENTS: [[&str; 6]; 4] = [
    [
        "0x62922fe67e80d4baa09f52f741e7340f99fdcabcb1edae2aa7e328795ee61a3f",
        "0x21cc196c89bf59d525c8a0bcbae29200c482c1cc4962c6d4700bc6342a5757ea",
        "0x06494268355f57073a9ea53175789e7bd2b373243bddd4a66dbc7e81d810f4cb",
        "0x0aa9c910c081b13f62cc42b896e35818cba9ec5c91a70d6eefb70de6da05b440",
        "0x18b2a13f0235a3f5717479e87fe0922ef9a905da8b5128dd4916aaa9a8e7ebb7",
        "0xcc3820913951a2beb49f9610c31fd1a6e4a939d9e3c6f47c63495f5858d971a6",
    ],
    [
        "0xaa5c44a77bf0590851c3a1389a5fc143feefee3b8820b264be66dc2020a9859a",
        "0x05f564eb8b632934e5e739df0b2ccf89f0a0e414a1aa96741c1523c2e2065d16",
        "0x2a89f5eceb82d1405aadade65b9c832ccfa63998311548db35372ee4aa4393f6",
        "0x016cf071345aeaef2202ffcae58f8821303db1381734e8f42355f6ccf2026231",
        "0xd33f0782c1a2c8f53d183ed5aff940393f52c09309e9bc4d41d2c94fb995b350",
        "0x63920edc70dfab5fd955ad7410eb95706441e7548142885d723bb3d13ebcbb3c",
    ],
    [
        "0xe6f32a60196c21215106a4c0559f62ddbfe89718f7f469f99bb342049bb6b614",
        "0x2c4b06af4870141834ec88934ae371559913d14464a95cb55f29e400c42b20fd",
        "0x1283acd6b71a6258e72761dd9fb77fcb002ccd8fdc1e08d9dd04898348b11a7c",
        "0x0bd037ba737c0e69ac1e5a3bdd9e4347c3218dea9f9f17be122a255f1173326d",
        "0x3fb917fdfbe1b06d73310d92b7aa5a2f6f208897efa55fdd8be990cc3d9c4e42",
        "0x38e1c6eceba606feb935b405a6889b2d8dbc292da98262dadd44608628b91bc8",
    ],
    [
        "0xb88033e369445e636ccacb705b84612a9bf01601ed208b051ea6a7e3c729d517",
        "0x0b5feb0fc9a3e6ca2ebbd867a5ba456739370a7331d4a6e8cb7df69e0e20df5e",
        "0x0673b70bfe02c316bf5f272d696f35dcda0205c758e43a0b778f31f307035650",
        "0x07e449de56d09c43266c5bd0716d7e8517201681324022f78a7cd7f4ab744509",
        "0x0dc5dfc330b03c55df7772baa852a2067405b2ebdccf27ee2b7984126ce89c08",
        "0x893d67a10e5694f10bb220090fb9e165b9c1d42bdbed73cff39bb24aa4074142",
    ],
];

/// The keys of the unpublished external identities 0 to 2 of key event 0 of identity 0: owner, nullifier, discovery,
/// decryption.
const UNPUBLISHED: [[&str; 4]; 3] = [
    [
        "0x85691f42d14b3467b61af3efdc39e9899eb443aba8e3d55bfdf09035a3420609",
        "0x0663a4f0b1e1754d0810e86443c3a1d485deb94dfe66399324b050aeea3deb78",
        "0x2f55df22b9768961145274db13a962100eeefe4a2e0fd3cf0337175742df2f0c",
        "0x01925a75d189b4e2a1eb07731c3419148dea2e267a705bbac52b593a9326715c",
    ],
    [
        "0xd586c78be9406872181d8594c464e9d77711a1bd46841b7e1ebca102800b33f4",
        "0x0067fe84ae4d446c3d274f87d0df63c31bee0d8e1664908cfd780411c8093ec0",
        "0x163966f7b74eae9e4aead04a37ad8a188102718e109cc2b27b86901edff346f9",
        "0x25ea0985443d74e544abad9d1c2126ffce263b5849d0163e9303c9895bb8791f",
    ],
    [
        "0xbc2ba0e644369e7d8e60a8f0448d9d9960d29cee53a528d4b04f176c4a02be2b",
        "0x0a5e7ffaa9a3e9b15aec376c5d959aa49bcf8c03d8cfb4a43f3ddeae74238956",
        "0x2d62c494e6fa65098ee54e45684ad9984e9533d069e523ce791d1863e16a648b",
        "0x1b88b6b2b737a9a20ccaaae2209d053a06b9ca49d6689b3e4367043f7ed89e44",
    ],
];

/// The owner key of key event 0 of identity 1.
const IDENTITY_1_OWNER_KEY: &str =
    "0x198fd3cd80de1b0a7b1f5c436b3efd8df48fac959def8cb75428d957839da973";

/// The issuer key of issuer identity 0: `m / PURPOSE' / 0' / 5' / 0'`.
const ISSUER_KEY: &str = "0x5f04f5b555de2aa58a2c914bbbe0177413a117e8c235bfbc482cff3304890206";

/// The owner, nullifier, discovery and decryption keys of an internal identity, as hexadecimal numbers.
fn keys(identity: &InternalIdentity) -> [String; 4] {
    [
        format!("0x{}", hex::encode(identity.owner_signing_key().to_bytes())),
        to_hex(identity.nullifier_key().0),
        format!(
            "0x{}",
            hex::encode(to_bytes(identity.discovery_secret_key().scalar()))
        ),
        format!(
            "0x{}",
            hex::encode(to_bytes(identity.decryption_key().scalar()))
        ),
    ]
}

fn hex32(bytes: &[u8; 32]) -> String {
    format!("0x{}", hex::encode(bytes))
}

#[test]
fn internal_identity_gives_the_known_keys_of_each_role_for_key_events_0_to_3() -> anyhow::Result<()>
{
    let phrase = phrase();
    for (sequence_number, expected) in (0..).zip(KEY_EVENTS) {
        let identity = phrase.internal_identity(0, sequence_number)?;
        assert_eq!(
            keys(&identity),
            expected[..4],
            "key event {sequence_number}"
        );
        let (key, chain_code) = phrase.derivation_secret(0, sequence_number)?.to_bytes();
        assert_eq!(
            [hex32(&key), hex32(&chain_code)],
            expected[4..],
            "the derivation secret of key event {sequence_number}"
        );
    }
    Ok(())
}

#[test]
fn unpublished_identity_gives_the_known_keys_of_each_role_for_indexes_0_to_2() -> anyhow::Result<()>
{
    let secret = phrase().derivation_secret(0, 0)?;
    for (index, expected) in (0..).zip(UNPUBLISHED) {
        assert_eq!(
            keys(&secret.unpublished_identity(index)?),
            expected,
            "index {index}"
        );
    }
    Ok(())
}

#[test]
fn unpublished_identity_needs_only_the_stored_bytes_of_the_derivation_secret() -> anyhow::Result<()>
{
    let (key, chain_code) = phrase().derivation_secret(0, 0)?.to_bytes();
    let stored = DerivationSecret::from_bytes(*key, *chain_code)?;
    assert_eq!(keys(&stored.unpublished_identity(2)?), UNPUBLISHED[2]);
    Ok(())
}

#[test]
fn internal_identity_of_another_identity_and_the_issuer_identity_have_their_own_keys()
-> anyhow::Result<()> {
    let phrase = phrase();
    assert_eq!(
        keys(&phrase.internal_identity(1, 0)?)[0],
        IDENTITY_1_OWNER_KEY
    );
    let issuer = keys(&phrase.issuer_identity(0)?);
    assert_eq!(issuer[0], ISSUER_KEY, "the owner key of role 5");
    assert_eq!(
        issuer[1..],
        KEY_EVENTS[0][1..4],
        "the other keys of key event 0"
    );
    Ok(())
}

#[test]
fn internal_identity_rejects_an_index_from_2_to_the_31() {
    let phrase = phrase();
    assert_eq!(
        phrase.internal_identity(0, 1 << 31).err(),
        Some(DerivationError::IndexTooLarge(1 << 31))
    );
    assert_eq!(
        phrase.internal_identity(u32::MAX, 0).err(),
        Some(DerivationError::IndexTooLarge(u32::MAX.into()))
    );
}

/// A case of a SLIP-0010 vector: the path, the chain code and the private key.
struct Case {
    path: &'static str,
    chain_code: &'static str,
    private: &'static str,
}

/// The four NIST P-256 test vectors of SLIP-0010: vector 1, vector 2, the derivation retry and the seed retry.
fn vectors() -> [(&'static str, Vec<Case>); 4] {
    let case = |path, chain_code, private| Case {
        path,
        chain_code,
        private,
    };
    [
        (
            "000102030405060708090a0b0c0d0e0f",
            vec![
                case(
                    "m",
                    "beeb672fe4621673f722f38529c07392fecaa61015c80c34f29ce8b41b3cb6ea",
                    "612091aaa12e22dd2abef664f8a01a82cae99ad7441b7ef8110424915c268bc2",
                ),
                case(
                    "m/0H",
                    "3460cea53e6a6bb5fb391eeef3237ffd8724bf0a40e94943c98b83825342ee11",
                    "6939694369114c67917a182c59ddb8cafc3004e63ca5d3b84403ba8613debc0c",
                ),
                case(
                    "m/0H/1",
                    "4187afff1aafa8445010097fb99d23aee9f599450c7bd140b6826ac22ba21d0c",
                    "284e9d38d07d21e4e281b645089a94f4cf5a5a81369acf151a1c3a57f18b2129",
                ),
                case(
                    "m/0H/1/2H",
                    "98c7514f562e64e74170cc3cf304ee1ce54d6b6da4f880f313e8204c2a185318",
                    "694596e8a54f252c960eb771a3c41e7e32496d03b954aeb90f61635b8e092aa7",
                ),
                case(
                    "m/0H/1/2H/2",
                    "ba96f776a5c3907d7fd48bde5620ee374d4acfd540378476019eab70790c63a0",
                    "5996c37fd3dd2679039b23ed6f70b506c6b56b3cb5e424681fb0fa64caf82aaa",
                ),
                case(
                    "m/0H/1/2H/2/1000000000",
                    "b9b7b82d326bb9cb5b5b121066feea4eb93d5241103c9e7a18aad40f1dde8059",
                    "21c4f269ef0a5fd1badf47eeacebeeaa3de22eb8e5b0adcd0f27dd99d34d0119",
                ),
            ],
        ),
        (
            "fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542",
            vec![
                case(
                    "m",
                    "96cd4465a9644e31528eda3592aa35eb39a9527769ce1855beafc1b81055e75d",
                    "eaa31c2e46ca2962227cf21d73a7ef0ce8b31c756897521eb6c7b39796633357",
                ),
                case(
                    "m/0",
                    "84e9c258bb8557a40e0d041115b376dd55eda99c0042ce29e81ebe4efed9b86a",
                    "d7d065f63a62624888500cdb4f88b6d59c2927fee9e6d0cdff9cad555884df6e",
                ),
                case(
                    "m/0/2147483647H",
                    "f235b2bc5c04606ca9c30027a84f353acf4e4683edbd11f635d0dcc1cd106ea6",
                    "96d2ec9316746a75e7793684ed01e3d51194d81a42a3276858a5b7376d4b94b9",
                ),
                case(
                    "m/0/2147483647H/1",
                    "7c0b833106235e452eba79d2bdd58d4086e663bc8cc55e9773d2b5eeda313f3b",
                    "974f9096ea6873a915910e82b29d7c338542ccde39d2064d1cc228f371542bbc",
                ),
                case(
                    "m/0/2147483647H/1/2147483646H",
                    "5794e616eadaf33413aa309318a26ee0fd5163b70466de7a4512fd4b1a5c9e6a",
                    "da29649bbfaff095cd43819eda9a7be74236539a29094cd8336b07ed8d4eff63",
                ),
                case(
                    "m/0/2147483647H/1/2147483646H/2",
                    "3bfb29ee8ac4484f09db09c2079b520ea5616df7820f071a20320366fbe226a7",
                    "bb0a77ba01cc31d77205d51d08bd313b979a71ef4de9b062f8958297e746bd67",
                ),
            ],
        ),
        (
            "000102030405060708090a0b0c0d0e0f",
            vec![
                case(
                    "m",
                    "beeb672fe4621673f722f38529c07392fecaa61015c80c34f29ce8b41b3cb6ea",
                    "612091aaa12e22dd2abef664f8a01a82cae99ad7441b7ef8110424915c268bc2",
                ),
                case(
                    "m/28578H",
                    "e94c8ebe30c2250a14713212f6449b20f3329105ea15b652ca5bdfc68f6c65c2",
                    "06f0db126f023755d0b8d86d4591718a5210dd8d024e3e14b6159d63f53aa669",
                ),
                case(
                    "m/28578H/33941",
                    "9e87fe95031f14736774cd82f25fd885065cb7c358c1edf813c72af535e83071",
                    "092154eed4af83e078ff9b84322015aefe5769e31270f62c3f66c33888335f3a",
                ),
            ],
        ),
        (
            "a7305bc8df8d0951f0cb224c0e95d7707cbdf2c6ce7e8d481fec69c7ff5e9446",
            vec![case(
                "m",
                "7762f9729fed06121fd13f326884c82f59aa95c57ac492ce8c9654e60efd130c",
                "3b8c18469a4634517d6d0b65448f8e6c62091b45540a1743c5846be55d47d88f",
            )],
        ),
    ]
}

fn bytes32(text: &str) -> anyhow::Result<[u8; 32]> {
    hex::decode(text)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("{text} is not 32 bytes"))
}

#[test]
fn bip0032_derives_the_four_slip10_vectors_of_nist_p256() -> anyhow::Result<()> {
    for (seed, cases) in vectors() {
        let master = ExtendedPrivateKey::<Curve>::new_slip10(&hex::decode(seed)?)?;
        for case in cases {
            let node = master.derive_slip10_path(&case.path.parse::<DerivationPath>()?)?;
            assert_eq!(
                node.chain_code(),
                bytes32(case.chain_code)?,
                "{}",
                case.path
            );
            assert_eq!(*node.to_bytes(), bytes32(case.private)?, "{}", case.path);
        }
    }
    Ok(())
}

#[test]
fn hardened_child_derives_each_hardened_step_of_the_slip10_vectors() -> anyhow::Result<()> {
    let mut steps = 0;
    for (_, cases) in vectors() {
        for pair in cases.windows(2) {
            let (parent, child) = (&pair[0], &pair[1]);
            let Some(index) = child
                .path
                .rsplit('/')
                .next()
                .and_then(|step| step.strip_suffix('H'))
            else {
                continue;
            };
            let node = DerivationSecret::from_bytes(
                bytes32(parent.private)?,
                bytes32(parent.chain_code)?,
            )?
            .hardened_child(index.parse()?)?;
            let (key, chain_code) = node.to_bytes();
            assert_eq!(
                (*key, *chain_code),
                (bytes32(child.private)?, bytes32(child.chain_code)?),
                "{}",
                child.path
            );
            steps += 1;
        }
    }
    assert_eq!(
        steps, 5,
        "the vectors have five hardened steps, one of them a retry"
    );
    Ok(())
}

#[test]
fn hardened_child_derives_the_nodes_that_bip0032_derives_below_a_derivation_secret()
-> anyhow::Result<()> {
    let phrase = phrase();
    let seed = bip39::Mnemonic::parse(phrase.to_string())?.to_seed_normalized("");
    let master = ExtendedPrivateKey::<Curve>::new_slip10(&seed)?;
    let secret = phrase.derivation_secret(0, 1)?;
    for index in 0..8 {
        for role in 0..4 {
            let path = [PURPOSE, 0, Role::DerivationSecret as u32, 1, index, role]
                .map(|step| ChildNumber::new(step, true))
                .into_iter()
                .collect::<Result<Vec<_>, _>>()?;
            let expected = path
                .into_iter()
                .try_fold(master.clone(), |node, step| node.derive_slip10_child(step))?;
            let (key, chain_code) = secret
                .hardened_child(index)?
                .hardened_child(role)?
                .to_bytes();
            assert_eq!(
                (*key, *chain_code),
                (*expected.to_bytes(), expected.chain_code()),
                "{index}'/{role}'"
            );
        }
    }
    Ok(())
}

#[test]
fn from_str_rejects_a_wrong_checksum_an_unknown_word_and_another_length() {
    let words = |words: &[&str]| words.join(" ");
    let cases = [
        (
            "a wrong checksum",
            words(&["abandon"; 24]),
            PhraseError::Checksum,
        ),
        (
            "an unknown word",
            words(&[["abandon"; 22].as_slice(), &["anoma", "art"]].concat()),
            PhraseError::UnknownWord(23),
        ),
        (
            "12 words",
            words(&[["abandon"; 11].as_slice(), &["about"]].concat()),
            PhraseError::WordCount(12),
        ),
        (
            "23 words",
            words(&["abandon"; 23]),
            PhraseError::WordCount(23),
        ),
        (
            "25 words",
            words(&[["abandon"; 24].as_slice(), &["art"]].concat()),
            PhraseError::WordCount(25),
        ),
        ("no word", String::new(), PhraseError::WordCount(0)),
    ];
    for (name, text, expected) in cases {
        assert_eq!(
            text.parse::<RecoveryPhrase>().err(),
            Some(expected),
            "{name}"
        );
    }
}

#[test]
fn display_gives_the_24_words_that_from_str_reads_and_debug_gives_none() -> anyhow::Result<()> {
    let phrase = RecoveryPhrase::generate();
    let words = phrase.to_string();
    assert_eq!(words.split(' ').count(), 24);
    assert_eq!(words.parse::<RecoveryPhrase>()?, phrase);
    assert_ne!(RecoveryPhrase::generate(), phrase, "each phrase is new");
    // NOTE: A check that no word occurs in the output fails for some phrases, as "act", "cover", "over" and "very" occur
    // in "RecoveryPhrase(<redacted>)".
    assert_eq!(format!("{phrase:?}"), "RecoveryPhrase(<redacted>)");
    Ok(())
}

#[test]
fn grumpkin_secret_key_rejects_a_zero_reduction() {
    assert_eq!(
        grumpkin_secret_key(Scalar::from(0u64), Role::DiscoveryKey).err(),
        Some(DerivationError::ZeroKey(Role::DiscoveryKey))
    );
    assert!(grumpkin_secret_key(Scalar::from(1u64), Role::DecryptionKey).is_ok());
}

#[test]
fn from_bytes_rejects_a_derivation_secret_that_is_not_a_p256_key() {
    assert_eq!(
        DerivationSecret::from_bytes([0; 32], [1; 32]).err(),
        Some(DerivationError::InvalidDerivationSecret)
    );
    assert_eq!(
        DerivationSecret::from_bytes([0xff; 32], [1; 32]).err(),
        Some(DerivationError::InvalidDerivationSecret)
    );
}
