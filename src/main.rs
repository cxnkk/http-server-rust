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

enum Method {
    Get,
    Post,
    Unknown,
}

enum Header {
    UserAgent,
    AcceptEncoding,
    ContentLength,
    Connection,
    Unknown,
}

impl Header {
    fn parse(header: &str) -> Self {
        match header {
            "Accept-Encoding" => Header::AcceptEncoding,
            "User-Agent" => Header::UserAgent,
            "Content-Length" => Header::ContentLength,
            "Connection" => Header::Connection,
            _ => Header::Unknown,
        }
    }
}

fn resolve_path(directory: &str, filename: &str) -> std::path::PathBuf {
    let mut path = std::path::PathBuf::from(directory);
    path.push(filename.trim_start_matches("/"));
    path
}

fn handle_connection(
    directory: String,
    buf_reader: &mut BufReader<TcpStream>,
) -> std::io::Result<(Vec<u8>, bool)> {
    let mut http_request = Vec::new();

    loop {
        let mut line = String::new();
        let bytes_read = buf_reader.read_line(&mut line)?;

        if bytes_read == 0 {
            return Ok((Vec::new(), true));
        }
        if line == "\r\n" {
            break;
        }
        http_request.push(line);
    }

    if http_request.is_empty() {
        return Ok((Vec::new(), true));
    }

    let req_line = &http_request[0];
    let mut parts = req_line.split_whitespace();

    let method_str = parts.next().unwrap_or("");
    let req_target = parts.next().unwrap_or("/");

    let method = match method_str {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => Method::Unknown,
    };

    let mut compression_scheme = String::new();
    let mut user_agent = String::new();
    let mut should_close = false;
    let mut body_size = 0;

    for line in &http_request {
        if let Some((key, value)) = line.split_once(":") {
            match Header::parse(key.trim()) {
                Header::AcceptEncoding => compression_scheme.push_str(value.trim()),
                Header::UserAgent => user_agent.push_str(value.trim()),
                Header::ContentLength => {
                    if let Ok(size) = value.trim().parse::<usize>() {
                        body_size = size;
                    }
                }
                Header::Connection => should_close = true,
                Header::Unknown => continue,
            }
        }
    }

    let connection_header = if should_close {
        "Connection: close\r\n"
    } else {
        ""
    };

    match req_target {
        "/" => Ok((
            format!("HTTP/1.1 200 OK\r\n{}\r\n", connection_header).into_bytes(),
            should_close,
        )),
        _ if req_target.starts_with("/echo/") => {
            let accepts_gzip = compression_scheme.split(",").any(|s| s.trim() == "gzip");
            let content = req_target.strip_prefix("/echo/").unwrap_or("");

            if accepts_gzip {
                let mut encoder = GzEncoder::new(Vec::new(), Compression::default());

                if encoder.write_all(content.as_bytes()).is_ok() {
                    if let Ok(compressed_bytes) = encoder.finish() {
                        let headers = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Encoding: gzip\r\n{}Content-Length: {}\r\n\r\n",
                            connection_header,
                            compressed_bytes.len(),
                        );
                        let mut response = headers.into_bytes();
                        response.extend_from_slice(&compressed_bytes);
                        return Ok((response, should_close));
                    }
                }
                return Ok((
                    "HTTP/1.1 500 Internal Server Error\r\n\r\n"
                        .to_string()
                        .into_bytes(),
                    should_close,
                ));
            }
            Ok((
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n{}Content-Length: {}\r\n\r\n{}",
                    connection_header,
                    content.len(),
                    content
                )
                .into_bytes(),
                should_close,
            ))
        }
        "/user-agent" => Ok((
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n{}Content-Length: {}\r\n\r\n{}",
                connection_header,
                user_agent.len(),
                user_agent
            )
            .into_bytes(),
            should_close,
        )),
        _ if req_target.starts_with("/files/") => {
            let filename = req_target.strip_prefix("/files/").unwrap_or("");
            let file_path = resolve_path(&directory, filename);

            match method {
                Method::Get => match fs::read(file_path) {
                    Ok(file_content) => {
                        let mut response = format!(
                                   "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n{}Content-Length: {}\r\n\r\n",
                                   connection_header,file_content.len(),
                               ).into_bytes();
                        response.extend(file_content);
                        Ok((response, should_close))
                    }
                    Err(_) => Ok((
                        "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes(),
                        should_close,
                    )),
                },
                Method::Post => match File::create(file_path) {
                    Ok(mut file) => {
                        let mut buffer = vec![0; body_size];

                        if buf_reader.read_exact(&mut buffer).is_ok() {
                            match file.write_all(&buffer) {
                                Ok(_) => Ok((
                                    format!("HTTP/1.1 201 Created\r\n{}\r\n", connection_header)
                                        .into_bytes(),
                                    should_close,
                                )),
                                Err(e) => {
                                    eprintln!("Failed to write to file: {e}");
                                    Ok((
                                        "HTTP/1.1 500 Internal Server Error\r\n\r\n"
                                            .to_string()
                                            .into_bytes(),
                                        should_close,
                                    ))
                                }
                            }
                        } else {
                            Ok((
                                "HTTP/1.1 400 Bad Request\r\n\r\n".to_string().into_bytes(),
                                should_close,
                            ))
                        }
                    }
                    Err(e) => {
                        eprintln!("Failed to create File: {e}");
                        Ok((
                            "HTTP/1.1 500 Internal Server Error\r\n\r\n"
                                .to_string()
                                .into_bytes(),
                            should_close,
                        ))
                    }
                },
                Method::Unknown => Ok((
                    "HTTP/1.1 405 Method not allowed\r\n\r\n"
                        .to_string()
                        .into_bytes(),
                    should_close,
                )),
            }
        }
        _ => Ok((
            "HTTP/1.1 404 Not Found\r\n\r\n".to_string().into_bytes(),
            should_close,
        )),
    }
}

fn main() {
    let mut args = std::env::args();
    let mut file = String::new();

    while let Some(arg) = args.next() {
        if arg == "--directory" {
            if let Some(dir) = args.next() {
                file = dir
            }
        }
    }

    let listener = TcpListener::bind("127.0.0.1:4221").unwrap();

    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                let cloned_file = file.clone();
                thread::spawn(move || {
                    let read_stream = stream.try_clone().expect("Failed to clone stream");
                    let mut buf_reader = BufReader::new(read_stream);

                    loop {
                        match handle_connection(cloned_file.clone(), &mut buf_reader) {
                            Ok(response) => {
                                if response.0.is_empty() {
                                    break;
                                }

                                if let Err(e) = stream.write_all(&response.0) {
                                    eprintln!("Failed to send response: {e}",);
                                    break;
                                }
                                let _ = stream.flush();

                                if response.1 {
                                    break;
                                }
                            }
                            Err(e) => {
                                eprintln!("Error processing request: {e}");
                                break;
                            }
                        }
                    }
                });
            }
            Err(e) => {
                println!("error: {}", e);
            }
        }
    }
}
