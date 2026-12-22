//! `StorageDisk`: upload storage on a Laravel for Rust disk.

use tbtop_admin::prelude::{Disk, StorageDisk};

#[tokio::test]
async fn a_storage_disk_stores_on_the_named_laravel_disk() {
    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .create();
    app.scope(async || {
        let fake = laravel::storage::fake("public").expect("fake public disk");
        let disk = StorageDisk::public();

        disk.put("docs/a.txt", b"hello".to_vec()).await.unwrap();
        fake.assert_contents("docs/a.txt", "hello").await;
        assert_eq!(
            disk.get("docs/a.txt").await.unwrap(),
            Some(b"hello".to_vec())
        );
        assert_eq!(disk.get("docs/missing.txt").await.unwrap(), None);
        assert!(disk.put("../escape.txt", Vec::new()).await.is_err());

        assert_eq!(disk.url("docs/a.txt"), "/storage/docs/a.txt");
        assert_eq!(
            StorageDisk::new("images")
                .url_prefix("/images/")
                .url("a.png"),
            "/images/a.png"
        );
    })
    .await;
}
