-- rekordbox 7.3 compares these counters before it updates an existing USB track.
-- TEMP keeps the triggers on this Writer's connection, out of the library schema.
CREATE TEMP TRIGGER rbxport_track_info_updated AFTER UPDATE ON main.djmdContent
WHEN (OLD.Title, OLD.Subtitle, OLD.ArtistID, OLD.AlbumID, OLD.GenreID, OLD.LabelID,
      OLD.OrgArtistID, OLD.RemixerID, OLD.ComposerID, OLD.Lyricist, OLD.ISRC,
      OLD.TrackNo, OLD.DiscNo, OLD.ReleaseYear, OLD.ReleaseDate, OLD.BPM, OLD.KeyID,
      OLD.ImagePath, OLD.Rating, OLD.ColorID, OLD.Commnt)
  IS NOT
     (NEW.Title, NEW.Subtitle, NEW.ArtistID, NEW.AlbumID, NEW.GenreID, NEW.LabelID,
      NEW.OrgArtistID, NEW.RemixerID, NEW.ComposerID, NEW.Lyricist, NEW.ISRC,
      NEW.TrackNo, NEW.DiscNo, NEW.ReleaseYear, NEW.ReleaseDate, NEW.BPM, NEW.KeyID,
      NEW.ImagePath, NEW.Rating, NEW.ColorID, NEW.Commnt)
BEGIN
    UPDATE djmdContent SET TrackInfoUpdated = COALESCE(TrackInfoUpdated, 0) + 1
    WHERE ID = NEW.ID;
END;

CREATE TEMP TRIGGER rbxport_cue_added AFTER INSERT ON main.djmdCue
WHEN NEW.rb_local_deleted = 0
BEGIN
    UPDATE djmdContent SET CueUpdated = COALESCE(CueUpdated, 0) + 1,
        rb_local_usn = NEW.rb_local_usn, updated_at = NEW.updated_at
    WHERE ID = NEW.ContentID AND rb_local_deleted = 0;
END;

-- Deleting and restoring a cue both change rb_local_deleted on the same row.
CREATE TEMP TRIGGER rbxport_cue_updated AFTER UPDATE ON main.djmdCue
WHEN (OLD.Kind, OLD.InMsec, OLD.OutMsec, OLD.BeatLoopSize, OLD.ActiveLoop,
      OLD.Color, OLD.ColorTableIndex, OLD.Comment, OLD.rb_local_deleted)
  IS NOT
     (NEW.Kind, NEW.InMsec, NEW.OutMsec, NEW.BeatLoopSize, NEW.ActiveLoop,
      NEW.Color, NEW.ColorTableIndex, NEW.Comment, NEW.rb_local_deleted)
BEGIN
    UPDATE djmdContent SET CueUpdated = COALESCE(CueUpdated, 0) + 1,
        rb_local_usn = NEW.rb_local_usn, updated_at = NEW.updated_at
    WHERE ID = NEW.ContentID AND rb_local_deleted = 0;
END;
