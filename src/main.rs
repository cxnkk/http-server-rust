use flate2::Compression;
use flate2::write::GzEncoder;
#[allow(unused_imports)]
use std::net::TcpListener;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    thread,
};

enum HttpMethod {
    Get,
    Post,
    NotFound,
}

impl HttpMethod {
    fn parse(method: &str) -> Self {
        match method {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            _ => HttpMethod::NotFound,
        }
    }
}

fn absolute_path(directory: String, request_target: &str) -> String {
    let filename = request_target.strip_prefix("/files").unwrap();

    let absolute_path = directory + filename;
    absolute_path
}

fn http_parser(directory: String, stream: &TcpStream) -> Vec<u8> {
    let mut buf_reader = BufReader::new(stream);
    let mut req_line = String::new();
    buf_reader.read_line(&mut req_line).unwrap();

    let http_method = req_line.split_whitespace().nth(0).unwrap();
    let req_target = req_line.split_whitespace().nth(1).unwrap_or("/");

    match req_target {
        "/" => "HTTP/1.1 200 OK\r\n\r\n".to_string().into_bytes(),
        _ if req_target.starts_with("/echo/") => {
            let mut compression_scheme = String::new();

            loop {
                let mut line = String::new();
                buf_reader.read_line(&mut line).unwrap();

                if let Some(value) = line.strip_prefix("Accept-Encoding: ") {
                    compression_scheme.push_str(value.trim());
                }

                if line == "\r\n" {
                    break;
                }
            }

            let multiple_comp_schemes: &Vec<&str> = &compression_scheme.split(",").collect();
            let mut result = String::new();

            for comp_scheme in multiple_comp_schemes {
                if comp_scheme.trim().contains("gzip") {
                    result = comp_scheme.to_string();
                }
            }

            // TODO: My task is to compress the request body and get the length of it inside this loop.
            if result.contains("gzip") {
                let req_body = req_target.strip_prefix("/echo/").unwrap();

                let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
                let _ = encoder.write_all(req_body.as_bytes());
                let compressed_bytes = encoder.finish().unwrap();

                let headers = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Encoding: {}\r\nContent-Length: {}\r\n\r\n",
                    result,
                    compressed_bytes.len(),
                );

                let mut response: Vec<u8> = Vec::new();
                response.extend_from_slice(headers.as_bytes());
                response.extend_from_slice(&compressed_bytes);
                response
            } else {
                let content = req_target.strip_prefix("/echo/").unwrap();

                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
                    content.len(),
                    content
                )
                .into_bytes()
            }
        }
        "/user-agent" => {
            let mut user_agent = String::new();

            loop {
                let mut line = String::new();
                buf_reader.read_line(&mut line).unwrap();

                if let Some(value) = line.strip_prefix("User-Agent: ") {
                    user_agent.push_str(value.trim());
                }

                if line == "\r\n" {
                    break;
                }
            }
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
                user_agent.len(),
                user_agent
            )
            .into_bytes()
        }
        _ if req_target.starts_with("/files/") => match HttpMethod::parse(http_method) {
            HttpMethod::Get => {
                let absolute_path = absolute_path(directory, req_target);

                if let Ok(file_content) = fs::read(absolute_path) {
                    let mut response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
                            file_content.len(),
                        ).into_bytes();
                    response.extend(file_content);
                    response
                } else {
                    "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes()
                }
            }
            HttpMethod::Post => {
                let absolute_path = absolute_path(directory, req_target);
                let mut file = File::create_new(absolute_path).unwrap();
                let mut content = Vec::<u8>::new();
                let mut body_size = 0;

                loop {
                    let mut line = String::new();
                    buf_reader.read_line(&mut line).unwrap();

                    if let Some(content_length) = line.strip_prefix("Content-Length: ") {
                        body_size = content_length.trim().parse::<usize>().unwrap();
                    }

                    if line == "\r\n" {
                        break;
                    }
                }

                let mut buffer: Vec<u8> = vec![0; body_size];
                buf_reader.read_exact(&mut buffer).unwrap();
                content.extend(buffer);

                let _ = file.write_all(&content);

                "HTTP/1.1 201 Created\r\n\r\n".to_string().into_bytes()
            }
            HttpMethod::NotFound => "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes(),
        },
        _ => "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes(),
    }
}

fn main() {
    let mut args = std::env::args();
    let mut file = String::new();

    while let Some(arg) = args.next() {
        if arg == "--directory" {
            let dir = args.next().unwrap();
            file = dir;
        }
    }

    let listener = TcpListener::bind("127.0.0.1:4221").unwrap();

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let cloned_file = file.clone();
                thread::spawn(move || {
                    let response = http_parser(cloned_file, &stream);

                    let mut stream = stream;
                    stream.write(&response).unwrap();
                });
            }
            Err(e) => {
                println!("error: {}", e);
            }
        }
    }
}
