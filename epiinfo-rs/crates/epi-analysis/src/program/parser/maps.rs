//! MAP, NEAREST and CLUSTERS.

use super::*;

impl Parser {
	/// MAP POINTS lat lon … or MAP COUNT(x) key :: {file} : attr …, then options.
	pub(super) fn parse_map(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let stmt = if self.is_kw("POINTS") {
			self.pos += 1;
			let (lat, lon, group) = self.map_lat_lon(
				"the latitude variable, e.g. MAP POINTS LATITUDE LONGITUDE",
			)?;
			let mut shapes = None;
			if self.is_op(":") {
				self.double_colon()?;
				shapes = Some(self.map_file(line)?);
			}
			Stmt::MapPoints(MapPointsSpec {
				lat,
				lon,
				group,
				shapes,
				title: None,
				background: false,
				cluster: false,
				radius: None,
				radius_group: None,
				group_rings: false,
				facilities: None,
				facility_name: None,
			})
		} else {
			self.map_areas(line)?
		};
		let opts = self.map_options(line)?;
		if opts.facility_name.is_some() && opts.facilities.is_none() {
			return Err(self.err_at(line, "FACILITYNAME needs FACILITIES".into()));
		}
		self.skip_newlines();
		Ok(match stmt {
			Stmt::MapAreas(MapAreasSpec {
				agg,
				var,
				key,
				shapes,
				feature_key,
				points,
				..
			}) => {
				self.validate_area_layers(line, &opts, points.is_some())?;
				self.validate_population(line, &agg, &opts)?;
				let dots = agg.eq_ignore_ascii_case("DOTS");
				if dots && opts.hotspots {
					return Err(self.err_at(
						line,
						"HOTSPOTS goes with shaded areas".into(),
					));
				}
				if dots != opts.dot_value.is_some() {
					let message = if dots {
						"MAP DOTS needs DOTVALUE = a positive whole number"
					} else {
						"DOTVALUE goes with MAP DOTS"
					};
					return Err(self.err_at(line, message.into()));
				}
				if dots && opts.denominator.is_some() {
					return Err(self.err_at(
						line,
						"DENOMINATOR goes with shaded areas, not DOTS"
							.into(),
					));
				}
				Stmt::MapAreas(MapAreasSpec {
					agg: if dots { "COUNT".into() } else { agg },
					var,
					key,
					shapes,
					feature_key,
					denominator: opts.denominator,
					population: opts.population,
					per: opts.per.unwrap_or(1000),
					smooth: opts.smooth,
					hotspots: opts.hotspots,
					dot_value: opts.dot_value,
					title: opts.title,
					background: opts.background,
					facilities: opts.facilities,
					facility_name: opts.facility_name,
					points,
				})
			}
			Stmt::MapPoints(m) => return self.map_point_options(line, m, opts),
			other => other,
		})
	}

	pub(super) fn validate_area_layers(
		&self,
		line: usize,
		opts: &MapOptions,
		has_points: bool,
	) -> Result<(), ParseError> {
		if opts.cluster && !has_points {
			return Err(self.err_at(
				line,
				"CLUSTER goes with points (MAP POINTS …, or POINTS after a shaded map)"
					.into(),
			));
		}
		if opts.group_rings {
			return Err(self.err_at(line, "GROUPRINGS goes with MAP POINTS".into()));
		}
		if opts.radius.is_some() || opts.radius_group.is_some() {
			return Err(self.err_at(line, "RADIUS goes with MAP POINTS".into()));
		}
		Ok(())
	}

	pub(super) fn validate_population(
		&self,
		line: usize,
		agg: &str,
		opts: &MapOptions,
	) -> Result<(), ParseError> {
		if opts.population.is_some() {
			if agg != "COUNT" && agg != "SUM" {
				return Err(self.err_at(
					line,
					"POPULATION works with COUNT or SUM".into(),
				));
			}
			if opts.denominator.is_some() {
				return Err(self.err_at(
					line,
					"choose either POPULATION or DENOMINATOR".into(),
				));
			}
		} else if opts.smooth {
			return Err(self.err_at(line, "SMOOTH needs POPULATION".into()));
		} else if opts.per.is_some() {
			return Err(self.err_at(line, "PER needs POPULATION".into()));
		}
		Ok(())
	}

	/// Check that the options go with a map of points, and put them in its spec.
	pub(super) fn map_point_options(
		&self,
		line: usize,
		mut m: MapPointsSpec,
		o: MapOptions,
	) -> Result<Stmt, ParseError> {
		if o.hotspots {
			return Err(self.err_at(line, "HOTSPOTS goes with shaded areas".into()));
		}
		if o.population.is_some() || o.per.is_some() || o.smooth {
			return Err(self.err_at(
				line,
				"POPULATION, PER and SMOOTH go with shaded areas".into(),
			));
		}
		if o.denominator.is_some() {
			return Err(self.err_at(
				line,
				"DENOMINATOR goes with shaded areas, not points".into(),
			));
		}
		if o.dot_value.is_some() {
			return Err(self.err_at(line, "DOTVALUE goes with MAP DOTS".into()));
		}
		if o.radius_group.is_some() && o.facilities.is_some() {
			return Err(
				self.err_at(line, "choose either RADIUSGROUP or FACILITIES".into())
			);
		}
		if o.radius_group.is_some() && o.radius.is_none() {
			return Err(self.err_at(line, "RADIUSGROUP needs RADIUS".into()));
		}
		if o.radius_group.is_some() && m.group.is_none() {
			return Err(self.err_at(
				line,
				"RADIUSGROUP needs a group variable after *".into(),
			));
		}
		m.title = o.title;
		m.background = o.background;
		m.cluster = o.cluster;
		m.radius = o.radius;
		if o.group_rings && m.group.is_none() {
			return Err(self
				.err_at(line, "GROUPRINGS needs a group variable after *".into()));
		}
		m.group_rings = o.group_rings;
		m.radius_group = o.radius_group;
		m.facilities = o.facilities;
		m.facility_name = o.facility_name;
		Ok(Stmt::MapPoints(m))
	}

	/// CLUSTERS id = lat lon date KM=k DAYS=d [MINCASES=n].
	pub(super) fn parse_clusters(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let output = self.ident("the cluster ID variable")?;
		self.expect_op("=")?;
		let lat = self.ident("the latitude variable")?;
		let lon = self.ident("the longitude variable")?;
		let date = self.ident("the date variable")?;
		let (mut km, mut days, mut min_cases) = (None, None, None);
		while !self.at_eol() {
			let key = self.ident("KM, DAYS or MINCASES")?.to_ascii_uppercase();
			self.expect_op("=")?;
			let Some(Tok::Num(value)) = self.next() else {
				return Err(self.err_at(line, format!("{key} needs a number")));
			};
			match key.as_str() {
				"KM" if km.is_none() && value.is_finite() && value >= 0.0 => {
					km = Some(value)
				}
				"DAYS" if days.is_none()
					&& (0.0..=f64::from(u32::MAX)).contains(&value)
					&& value.fract() == 0.0 =>
				{
					days = Some(value as i64)
				}
				"MINCASES"
					if min_cases.is_none()
						&& (1.0..=f64::from(u32::MAX)).contains(&value)
						&& value.fract() == 0.0 =>
				{
					min_cases = Some(value as usize)
				}
				_ => {
					return Err(self.err_at(
						line,
						format!(
							"invalid or repeated CLUSTERS option {key}"
						),
					))
				}
			}
		}
		self.end_line()?;
		let km = km.ok_or_else(|| self.err_at(line, "CLUSTERS needs KM".into()))?;
		let days = days.ok_or_else(|| self.err_at(line, "CLUSTERS needs DAYS".into()))?;
		Ok(Stmt::Clusters(ClustersSpec {
			output,
			lat,
			lon,
			date,
			km,
			days,
			min_cases: min_cases.unwrap_or(2),
		}))
	}

	/// NEAREST distance [name] = lat lon :: {file} and its name field.
	pub(super) fn parse_nearest(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let distance = self.ident("the distance variable")?;
		let name = if self.is_op("=") {
			None
		} else {
			Some(self.ident("the nearest facility variable")?)
		};
		if name.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(&distance)) {
			return Err(self.err_at(
				line,
				"NEAREST needs two different output variables".into(),
			));
		}
		self.expect_op("=")?;
		let lat = self.ident("the latitude variable")?;
		let lon = self.ident("the longitude variable")?;
		self.double_colon()?;
		let file = match self.next() {
			Some(Tok::Brace(file) | Tok::Str(file)) => file,
			_ => {
				return Err(self.err_at(
					line,
					"NEAREST needs a facilities file in braces".into(),
				))
			}
		};
		let name_field = if self.is_kw("FACILITYNAME") {
			self.pos += 1;
			self.expect_op("=")?;
			match self.next() {
				Some(Tok::Str(name)) => Some(name),
				_ => {
					return Err(self.err_at(
						line,
						"FACILITYNAME needs a field name in quotes".into(),
					))
				}
			}
		} else {
			None
		};
		self.end_line()?;
		Ok(Stmt::Nearest(NearestSpec { distance, name, lat, lon, file, name_field }))
	}

	/// The map file in braces or quotes.
	pub(super) fn map_file(&mut self, line: usize) -> Result<String, ParseError> {
		match self.next() {
			Some(Tok::Brace(f)) | Some(Tok::Str(f)) => Ok(f),
			_ => Err(self.err_at(
				line,
				"MAP needs the map file in braces, e.g. :: {counties.kml}".into(),
			)),
		}
	}

	/// `lat lon [* group]`; `lat_hint` names the latitude in the error.
	pub(super) fn map_lat_lon(
		&mut self,
		lat_hint: &str,
	) -> Result<(String, String, Option<String>), ParseError> {
		let lat = self.ident(lat_hint)?;
		let lon = self.ident("the longitude variable after the latitude")?;
		let mut group = None;
		if self.is_op("*") {
			self.pos += 1;
			group = Some(self.ident("a variable to colour the points by")?);
		}
		Ok((lat, lon, group))
	}

	/// `AGG(var) key :: {file} : attr [POINTS lat lon [* group]]`: areas or dot density.
	pub(super) fn map_areas(&mut self, line: usize) -> Result<Stmt, ParseError> {
		let agg = self.ident(
			"COUNT, SUM, AVG, MIN or MAX, e.g. MAP COUNT(ID) COUNTY :: {counties.kml} : NAME",
		)?;
		if crate::map::Agg::parse(&agg).is_none() && !agg.eq_ignore_ascii_case("DOTS") {
			return Err(self.err_at(
				line,
				format!(
					"MAP {agg}: use COUNT, SUM, AVG, MIN, MAX, DOTS, or POINTS"
				),
			));
		}
		self.expect_op("(")?;
		let var = if self.is_op("*") {
			self.pos += 1;
			"*".to_string()
		} else {
			self.ident("the variable inside the brackets")?
		};
		self.expect_op(")")?;
		let key = self.ident("the variable naming each area, e.g. COUNTY")?;
		self.double_colon()?;
		let shapes = self.map_file(line)?;
		self.expect_op(":")?;
		let feature_key =
			match self.next() {
				Some(Tok::Ident(k)) | Some(Tok::Str(k)) => k,
				_ => return Err(self.err_at(
					line,
					"after the map file: the areas' attribute that matches the key, e.g. : NAME"
						.into(),
				)),
			};
		let var = if var == "*" { key.clone() } else { var };
		// the records on top: POINTS lat lon [* group]
		let mut points = None;
		if self.is_kw("POINTS") {
			self.pos += 1;
			points = Some(self.map_lat_lon("the latitude variable after POINTS")?);
		}
		Ok(Stmt::MapAreas(MapAreasSpec {
			agg: agg.to_ascii_uppercase(),
			var,
			key,
			shapes,
			feature_key,
			denominator: None,
			population: None,
			per: 1000,
			smooth: false,
			hotspots: false,
			dot_value: None,
			title: None,
			background: false,
			facilities: None,
			facility_name: None,
			points,
		}))
	}

	/// MAP options to the end of the line.
	pub(super) fn map_options(&mut self, line: usize) -> Result<MapOptions, ParseError> {
		let mut o = MapOptions::default();
		while !self.at_eol() {
			let k = self.ident("an option (DENOMINATOR = var, TITLETEXT = \"...\", BACKGROUND = STREETS, CLUSTER)")?.to_ascii_uppercase();
			if k == "RUNSILENT" {
				continue;
			}
			if k == "GROUPRINGS" {
				o.group_rings = true;
				continue;
			}
			if k == "HOTSPOTS" {
				o.hotspots = true;
				continue;
			}
			if k == "SMOOTH" {
				o.smooth = true;
				continue;
			}
			if k == "CLUSTER" {
				o.cluster = true;
				continue;
			}
			self.expect_op("=")?;
			match (k.as_str(), self.next()) {
				("DENOMINATOR", Some(Tok::Ident(v))) => o.denominator = Some(v),
				("POPULATION", Some(Tok::Str(attr))) => o.population = Some(attr),
				("PER", Some(Tok::Num(n)))
					if [100.0, 1000.0, 10000.0, 100000.0].contains(&n) =>
				{
					o.per = Some(n as u32);
				}
				("PER", _) => {
					return Err(self.err_at(
						line,
						"PER is 100, 1000, 10000, or 100000".into(),
					))
				}
				("DOTVALUE", Some(Tok::Num(n))) => {
					if !n.is_finite()
						|| n <= 0.0 || n.fract() != 0.0 || n > usize::MAX as f64
					{
						return Err(self.err_at(
							line,
							"DOTVALUE is a positive whole number"
								.into(),
						));
					}
					o.dot_value = Some(n as usize);
				}
				("RADIUS", Some(Tok::Num(km))) => {
					if !km.is_finite() || km <= 0.0 {
						return Err(self.err_at(line, "RADIUS is a distance in kilometres above zero".into()));
					}
					o.radius = Some(km);
				}
				("RADIUSGROUP", Some(Tok::Str(value))) => {
					o.radius_group = Some(value)
				}
				("TITLETEXT", Some(Tok::Str(t))) => o.title = Some(t),
				("FACILITIES", Some(Tok::Brace(path) | Tok::Str(path))) => {
					o.facilities = Some(path)
				}
				("FACILITYNAME", Some(Tok::Str(name))) => {
					o.facility_name = Some(name)
				}
				("BACKGROUND", Some(Tok::Ident(v) | Tok::Str(v))) => {
					o.background = self.map_background(line, &v)?;
				}
				("OUTTABLE" | "TEMPLATE", Some(_)) => {}
				(k, _) => {
					return Err(self.err_at(
						line,
						format!(
						"MAP: {k} is not an option here (DENOMINATOR = var, TITLETEXT = \"...\")"
					),
					))
				}
			}
		}
		Ok(o)
	}

	/// BACKGROUND = STREETS (OpenStreetMap) or NONE.
	pub(super) fn map_background(&self, line: usize, v: &str) -> Result<bool, ParseError> {
		match v.to_ascii_uppercase().as_str() {
			"STREETS" | "OPENSTREETMAP" | "OSM" | "ON" | "YES" => Ok(true),
			"NONE" | "OFF" | "NO" => Ok(false),
			_ => Err(self.err_at(
				line,
				"BACKGROUND is STREETS (OpenStreetMap) or NONE".into(),
			)),
		}
	}
}
