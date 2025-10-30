use postgres::{Client, NoTls};
use postgres::Error as PostgresError;
use std::net::{TcpListener, TcpStream};
use std::io::{Read, Write};
use std::env;

#[macro_use]
extern crate serde_derive;
extern crate serde_json;

const OK_RESPONSE: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n";
const NOT_FOUND: &str = "HTTP/1.1 404 NOT FOUND\r\n\r\n";
const INTERNAL_ERROR: &str = "HTTP/1.1 500 INTERNAL ERROR\r\n\r\n";

#[derive(Serialize, Deserialize)]
struct User {
    id: Option<i32>,
    name: String,
    email: String,
}

// Теперь строку подключения читаем в main
fn main() {
    let db_url = env::var("DATABASE_URL").expect("DATABASE_URL must be set");

    // Инициализация базы данных (создание таблицы)
    if let Err(e) = set_database(&db_url) {
        eprintln!("Error setting database: {}", e);
        return;
    }

    let listener = TcpListener::bind("0.0.0.0:8080").expect("Failed to bind to port 8080");
    println!("Server listening on port 8080");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => handle_client(stream, &db_url),
            Err(e) => eprintln!("Unable to connect: {}", e),
        }
    }
}

fn handle_client(mut stream: TcpStream, db_url: &str) {
    let mut buffer = [0; 1024];
    let mut request = String::new();

    match stream.read(&mut buffer) {
        Ok(size) => {
            request.push_str(&String::from_utf8_lossy(&buffer[..size]));
            let (status_line, content) = if request.starts_with("POST /users") {
                handle_post_request(&request, db_url)
            } else if request.starts_with("GET /users/") {
                handle_get_request(&request, db_url)
            } else if request.starts_with("GET /users") {
                handle_get_all_request(db_url)
            } else if request.starts_with("PUT /users/") {
                handle_put_request(&request, db_url)
            } else if request.starts_with("DELETE /users/") {
                handle_delete_request(&request, db_url)
            } else {
                (NOT_FOUND.to_string(), "404 not found".to_string())
            };
            let response = format!("{}{}", status_line, content);
            stream.write_all(response.as_bytes()).unwrap();
        }
        Err(e) => eprintln!("Unable to read stream: {}", e),
    }
}

fn handle_post_request(request: &str, db_url: &str) -> (String, String) {
    match (get_user_request_body(request), Client::connect(db_url, NoTls)) {
        (Ok(user), Ok(mut client)) => {
            let result = client.execute(
                "INSERT INTO users (name, email) VALUES ($1, $2)",
                &[&user.name, &user.email],
            );
            match result {
                Ok(_) => (OK_RESPONSE.to_string(), r#"{"message":"user created"}"#.to_string()),
                Err(_) => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
            }
        }
        _ => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
    }
}

fn handle_get_request(request: &str, db_url: &str) -> (String, String) {
    let id_str = get_id(request);
    match (id_str.parse::<i32>(), Client::connect(db_url, NoTls)) {
        (Ok(id), Ok(mut client)) => match client.query_one("SELECT id, name, email FROM users WHERE id = $1", &[&id]) {
            Ok(row) => {
                let user = User {
                    id: Some(row.get(0)),
                    name: row.get(1),
                    email: row.get(2),
                };
                let user_json = serde_json::to_string(&user).unwrap_or_else(|_| "{}".to_string());
                (OK_RESPONSE.to_string(), user_json)
            }
            Err(_) => (NOT_FOUND.to_string(), "User not found".to_string()),
        },
        _ => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
    }
}

fn handle_get_all_request(db_url: &str) -> (String, String) {
    match Client::connect(db_url, NoTls) {
        Ok(mut client) => {
            let mut users = Vec::new();
            let rows = client.query("SELECT id, name, email FROM users", &[]).unwrap_or_default();
            for row in rows {
                users.push(User {
                    id: Some(row.get(0)),
                    name: row.get(1),
                    email: row.get(2),
                });
            }
            let users_json = serde_json::to_string(&users).unwrap_or_else(|_| "[]".to_string());
            (OK_RESPONSE.to_string(), users_json)
        }
        Err(_) => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
    }
}

fn handle_put_request(request: &str, db_url: &str) -> (String, String) {
    let id_str = get_id(request);
    match (id_str.parse::<i32>(), get_user_request_body(request), Client::connect(db_url, NoTls)) {
        (Ok(id), Ok(user), Ok(mut client)) => {
            let result = client.execute(
                "UPDATE users SET name = $1, email = $2 WHERE id = $3",
                &[&user.name, &user.email, &id],
            );
            match result {
                Ok(_) => (OK_RESPONSE.to_string(), r#"{"message":"user updated"}"#.to_string()),
                Err(_) => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
            }
        }
        _ => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
    }
}

fn handle_delete_request(request: &str, db_url: &str) -> (String, String) {
    let id_str = get_id(request);
    match (id_str.parse::<i32>(), Client::connect(db_url, NoTls)) {
        (Ok(id), Ok(mut client)) => {
            match client.execute("DELETE FROM users WHERE id = $1", &[&id]) {
                Ok(rows_affected) => {
                    if rows_affected == 0 {
                        (NOT_FOUND.to_string(), "User not found".to_string())
                    } else {
                        (OK_RESPONSE.to_string(), r#"{"message":"user deleted"}"#.to_string())
                    }
                }
                Err(_) => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
            }
        }
        _ => (INTERNAL_ERROR.to_string(), "Internal error".to_string()),
    }
}

fn set_database(db_url: &str) -> Result<(), PostgresError> {
    let mut client = Client::connect(db_url, NoTls)?;
    client.batch_execute(
        "
        CREATE TABLE IF NOT EXISTS users (
            id SERIAL PRIMARY KEY,
            name VARCHAR NOT NULL,
            email VARCHAR NOT NULL
        );
        "
    )?;
    Ok(())
}

fn get_id(request: &str) -> &str {
    request.split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .split('/')
        .nth(2)
        .unwrap_or_default()
}

fn get_user_request_body(request: &str) -> Result<User, serde_json::Error> {
    let body = request.split("\r\n\r\n").nth(1).unwrap_or_default();
    serde_json::from_str(body)
}
