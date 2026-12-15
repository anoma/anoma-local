use anoma_arm::Fr;
use anoma_arm::app_data::DeletionCriterion;
use anoma_discovery::{
    Discovery, DiscoveryPublicKeys, GrumpkinDiscovery, GrumpkinPublicKeys, GrumpkinSecretKeys,
};

fn plaintext() -> Vec<Fr> {
    [1u64, 2, 3].map(Fr::from).to_vec()
}

#[test]
fn discover_gives_the_plaintext_to_the_receiver() -> anyhow::Result<()> {
    let keys = GrumpkinSecretKeys::random();

    let app_data =
        GrumpkinDiscovery.app_data(&keys.public_keys(), &plaintext(), DeletionCriterion::Never)?;

    assert_eq!(
        GrumpkinDiscovery.discover(&app_data, &keys),
        Some(vec![plaintext()])
    );
    Ok(())
}

#[test]
fn app_data_gives_blobs_with_the_deletion_criterion_that_discover_reads() -> anyhow::Result<()> {
    let keys = GrumpkinSecretKeys::random();
    for criterion in [DeletionCriterion::Immediately, DeletionCriterion::Never] {
        let app_data = GrumpkinDiscovery.app_data(&keys.public_keys(), &plaintext(), criterion)?;

        let blobs: Vec<_> = app_data
            .resource_payload
            .iter()
            .chain(&app_data.discovery_payload)
            .collect();
        assert_eq!(
            blobs.len(),
            2,
            "{criterion:?}: a resource blob and a discovery blob"
        );
        assert!(
            blobs
                .iter()
                .all(|blob| blob.deletion_criterion == criterion),
            "{criterion:?}: each blob has the deletion criterion"
        );
        assert_eq!(
            GrumpkinDiscovery.discover(&app_data, &keys),
            Some(vec![plaintext()]),
            "{criterion:?}"
        );
    }
    Ok(())
}

#[test]
fn discover_finds_nothing_for_another_receiver() -> anyhow::Result<()> {
    let app_data = GrumpkinDiscovery.app_data(
        &GrumpkinSecretKeys::random().public_keys(),
        &plaintext(),
        DeletionCriterion::Never,
    )?;

    assert_eq!(
        GrumpkinDiscovery.discover(&app_data, &GrumpkinSecretKeys::random()),
        None
    );
    Ok(())
}

#[test]
fn discover_finds_no_plaintext_for_a_receiver_that_has_only_the_discovery_key() -> anyhow::Result<()>
{
    let keys = GrumpkinSecretKeys::random();
    let app_data =
        GrumpkinDiscovery.app_data(&keys.public_keys(), &plaintext(), DeletionCriterion::Never)?;
    let other = GrumpkinSecretKeys {
        encryption_key: GrumpkinSecretKeys::random().encryption_key,
        ..keys
    };

    assert_eq!(
        GrumpkinDiscovery.discover(&app_data, &other),
        Some(Vec::new())
    );
    Ok(())
}

#[test]
fn from_fields_gives_the_public_keys_that_to_fields_encoded() {
    let public_keys = GrumpkinSecretKeys::random().public_keys();

    assert_eq!(
        GrumpkinPublicKeys::from_fields(&public_keys.to_fields()),
        Some(public_keys)
    );
}

#[test]
fn from_fields_fails_on_an_extra_field() {
    let mut fields = GrumpkinSecretKeys::random().public_keys().to_fields();
    assert!(
        GrumpkinPublicKeys::from_fields(&fields).is_some(),
        "the premise is that the encoding decodes"
    );

    fields.push(Fr::from(0u64));

    assert_eq!(GrumpkinPublicKeys::from_fields(&fields), None);
}
