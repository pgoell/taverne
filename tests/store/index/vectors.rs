use taverne::store::index::vectors::{Item, Vectors};

use crate::Scratch;

fn item(hash: i64, index: i64, text: &str) -> (Item, Vec<f32>) {
    let vector = match text {
        "north" => vec![1.0, 0.0],
        "east" => vec![0.0, 1.0],
        _ => vec![1.0, 1.0],
    };
    (
        Item {
            hash,
            index,
            text: text.to_owned(),
        },
        vector,
    )
}

fn texts(found: &[taverne::store::index::vectors::Found]) -> Vec<&str> {
    found.iter().map(|hit| hit.item.text.as_str()).collect()
}

#[test]
fn a_query_answers_the_closest_items_over_its_collections_above_the_threshold() {
    let scratch = Scratch::new("vectors-query");
    let store = Vectors::new(&scratch.open());
    store
        .insert("m", "a", &[item(1, 0, "north"), item(2, 1, "between")])
        .unwrap();
    store.insert("m", "b", &[item(3, 0, "east")]).unwrap();
    let both = ["a".to_owned(), "b".to_owned()];

    let found = store.query("m", &both, &[1.0, 0.1], 5, 0.25).unwrap();
    assert_eq!(texts(&found), ["north", "between"]);
    assert_eq!(found[0].collection, "a");

    let found = store.query("m", &both, &[1.0, 0.1], 1, 0.0).unwrap();
    assert_eq!(texts(&found), ["north"]);
}

#[test]
fn each_model_keeps_its_own_items() {
    let scratch = Scratch::new("vectors-models");
    let store = Vectors::new(&scratch.open());
    store.insert("one", "a", &[item(1, 0, "north")]).unwrap();

    assert!(store.hashes("two", "a").unwrap().is_empty());
    let a = ["a".to_owned()];
    assert!(
        store
            .query("two", &a, &[1.0, 0.0], 5, 0.0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn removing_a_hash_takes_every_chunk_of_it_and_purging_empties_a_collection() {
    let scratch = Scratch::new("vectors-remove");
    let store = Vectors::new(&scratch.open());
    store
        .insert(
            "m",
            "a",
            &[item(1, 0, "north"), item(1, 0, "east"), item(2, 1, "x")],
        )
        .unwrap();
    store.insert("other", "a", &[item(5, 0, "north")]).unwrap();

    store.remove("m", "a", &[1]).unwrap();
    assert_eq!(
        store
            .hashes("m", "a")
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        [2]
    );

    store.purge("a").unwrap();
    assert!(store.hashes("m", "a").unwrap().is_empty());
    assert!(store.hashes("other", "a").unwrap().is_empty());
}

#[test]
fn a_file_that_is_no_store_is_replaced_by_an_empty_one() {
    let scratch = Scratch::new("vectors-garbage");
    let data = scratch.open();
    std::fs::create_dir_all(data.vectors().parent().unwrap()).unwrap();
    std::fs::write(data.vectors(), "not a database, not at all, ".repeat(100)).unwrap();
    let store = Vectors::new(&data);

    assert!(store.hashes("m", "a").unwrap().is_empty());
    store.insert("m", "a", &[item(1, 0, "north")]).unwrap();
    assert_eq!(store.hashes("m", "a").unwrap().len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn run_offloads_vector_queries_to_blocking_pool() {
    let scratch = Scratch::new("vectors-blocking");
    let store = Vectors::new(&scratch.open());
    let worker_thread = std::thread::current().id();

    let insert_thread = store
        .run(|store| {
            store.insert("m", "a", &[item(1, 0, "north"), item(2, 1, "east")])?;
            Ok(std::thread::current().id())
        })
        .await
        .unwrap();
    assert_ne!(insert_thread, worker_thread);

    let (query_thread, found) = store
        .run(|store| {
            let found = store.query("m", &["a".to_owned()], &[1.0, 0.0], 1, 0.5)?;
            Ok((std::thread::current().id(), found))
        })
        .await
        .unwrap();
    assert_ne!(query_thread, worker_thread);
    assert_eq!(texts(&found), ["north"]);
}
