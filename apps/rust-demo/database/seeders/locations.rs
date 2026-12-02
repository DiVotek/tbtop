use laravel::db::seeder;
use laravel::model::create;

use crate::models::{City, Country, User};

/// A city and the people who live there.
type CityPeople = (&'static str, &'static [&'static str]);

/// Countries -> cities -> people, for the dependent-fields and live-region demos.
const LOCATIONS: &[(&str, &[CityPeople])] = &[
    (
        "Ukraine",
        &[
            ("Kyiv", &["Olena Koval", "Dmytro Savchenko"]),
            ("Lviv", &["Sofia Melnyk", "Andrii Boyko"]),
        ],
    ),
    (
        "Poland",
        &[
            ("Warsaw", &["Jan Kowalski", "Anna Wojcik"]),
            ("Krakow", &["Piotr Lewandowski"]),
        ],
    ),
    (
        "Germany",
        &[
            ("Berlin", &["Lukas Becker", "Mia Schmidt"]),
            ("Munich", &["Leon Fischer"]),
        ],
    ),
];

#[seeder]
pub async fn locations() -> laravel::Result<()> {
    for (country_name, cities) in LOCATIONS {
        let country = Country::first_or_create(
            Country::name.eq(*country_name),
            create!(Country {
                name: *country_name,
                ..
            }),
        )
        .await?;
        for (city_name, people) in *cities {
            let city = City::first_or_create(
                City::country_id.eq(country.id) & City::name.eq(*city_name),
                create!(City {
                    country: &country,
                    name: *city_name,
                    ..
                }),
            )
            .await?;
            for person in *people {
                let email = format!("{}@demo.test", person.to_lowercase().replace(' ', "-"));
                User::first_or_create(
                    User::email.eq(&email),
                    create!(User {
                        name: *person,
                        email: &email,
                        password: "password",
                        role: "user",
                        city_id: city.id,
                        ..
                    }),
                )
                .await?;
            }
        }
    }
    Ok(())
}
